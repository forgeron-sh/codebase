//! `codebase run <target>... [--jobs N] [--continue] [--fail-fast] [--kill-grace <duration>]
//! [--platform <id>] [--affected --base <rev>] [--json <file>] [--annotate github]
//! [--observe [--observe-report <file>]]` (MIS-0026, MIS-0039, MIS-0041, MIS-0042): runs the tasks of the plan of the targets (`codebase plan`,
//! a workflow expanded into its steps, its built-in steps run as tasks: MIS-0033) on this machine, in the order of the graph, in parallel up to a bound, each with a strict
//! environment and the PATH of `codebase exec`. There is no cache: every task runs every time.
//!
//! The decisions (order, slots, failures, retries, timeouts, Ctrl-C) are the scheduler's, in
//! `codebase-run`; this module checks the contract, builds what each task needs before any
//! process starts (`prepare`), and runs the processes (`process`), each task of a class in a
//! machine-wide slot of that class (`codebase-broker`, `docs/resources.md`). With `--observe`,
//! the tasks run one at a time, and `observe` reports the files each wrote outside its declared
//! outputs (`docs/observe.md`): it never changes the exit code.
//!
//! With `--json <file>`, the run is also written as a `codebase-run/1` document once it has
//! started, whatever its end (`codebase_run::document`); a plan or contract error writes
//! nothing.
//!
//! Exit codes: 0 every task succeeded (a flaky one too); 1 a task failed, timed out or was
//! skipped, or a plan error; 2 the contract is invalid or cannot be run as it is, or a usage
//! error; 4 the environment (a tool not installed, a command not found); 130 interrupted.

mod observe;
mod output;
mod prepare;
mod process;
mod reports;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use codebase_run::document::{Seen, TestOutcome, document_steps, to_json};
use codebase_run::{
    Millis, OnFailure, Outcome, State, Step, StepReport, Task, parse_duration, run_steps,
    summary_steps,
};
use codebase_tools::Platform;

use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT};
use output::Output;
use process::{Message, Processes};

/// What the command line asked for.
pub(crate) struct Options {
    pub(crate) targets: Vec<String>,
    pub(crate) jobs: Option<u32>,
    pub(crate) on_failure: OnFailure,
    pub(crate) kill_grace: Millis,
    pub(crate) platform: Option<Platform>,
    /// `--affected --base <rev>`: the revision (MIS-0039).
    pub(crate) base: Option<String>,
    /// `--observe` (MIS-0042).
    pub(crate) observe: bool,
    /// `--observe-report <file>`, relative to the current directory.
    pub(crate) observe_report: Option<PathBuf>,
    /// `--json <file>`: where the run's `codebase-run/1` document is written (MIS-0041).
    pub(crate) json: Option<PathBuf>,
    /// `--annotate github`: the flaky tasks and tests as workflow commands after the summary.
    pub(crate) annotate: bool,
}

pub(crate) fn run(options: &Options) -> ExitCode {
    match go(options) {
        Ok(code) | Err(code) => code,
    }
}

/// `--jobs`, or the CPUs of the machine (1 when unknown).
fn jobs(asked: Option<u32>) -> u32 {
    asked.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .ok()
            .and_then(|n| u32::try_from(n.get()).ok())
            .unwrap_or(1)
    })
}

fn go(options: &Options) -> Result<ExitCode, ExitCode> {
    let targets: Vec<&str> = options.targets.iter().map(String::as_str).collect();
    // With `--affected`, the change is analysed here, before any task starts.
    let (plan, contract) = crate::plan::build(&targets, options.base.as_deref(), options.platform)?;
    let ready = prepare::prepare(&plan, &contract, options.platform)?;
    // The built-in steps first, in the order of `prepare`: they have no project and no
    // `needs`, and nothing needs them; the positions of the tasks follow them.
    let offset = plan.builtins.len();
    let mut tasks = Vec::with_capacity(offset + plan.tasks.len());
    for builtin in &plan.builtins {
        tasks.push(Task {
            project: String::new(),
            name: builtin.id.clone(),
            needs: Vec::new(),
            cpus: 1,
            retries: 0,
            timeout: None,
        });
    }
    for task in &plan.tasks {
        let timeout = match &task.timeout {
            Some(text) => Some(parse_duration(text).ok_or_else(|| {
                crate::print::stderr(&format!(
                    "error: the timeout `{}` of `{}` is not a duration\n",
                    codebase_store::escape_control(text),
                    codebase_store::escape_control(&task.id)
                ));
                ExitCode::from(EXIT_CONTRACT)
            })?),
            None => None,
        };
        tasks.push(Task {
            project: task.project.clone(),
            name: task.name.clone(),
            needs: task
                .needs
                .iter()
                .filter_map(|need| plan.tasks.iter().position(|t| &t.id == need))
                .map(|position| offset + position)
                .collect(),
            cpus: task.resources.as_ref().and_then(|r| r.cpus).unwrap_or(1),
            retries: task.retries.unwrap_or(0),
            timeout,
        });
    }
    let steps = plan_steps(&plan);
    let output = Output::start().map_err(|error| {
        crate::print::stderr(&format!(
            "error: the threads that print the tasks' output cannot be started: {error}\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let (sender, receiver) = mpsc::channel();
    let interrupts = sender.clone();
    // Read by a snapshot of `--observe`, which stops at once on a Ctrl-C.
    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&interrupted);
    // With the `termination` feature of ctrlc, SIGTERM and SIGHUP come here too: the tasks
    // run in their own groups, so a closed terminal or a `kill` would not reach them.
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::Relaxed);
        interrupts.send(Message::Interrupt).ok();
    })
    .map_err(|error| {
        crate::print::stderr(&format!(
            "error: the Ctrl-C handler cannot be installed: {error}; no task is started, since one could not be stopped\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let observer = options.observe.then(|| {
        let tasks = plan
            .builtins
            .iter()
            .map(|builtin| observe::Observed {
                id: builtin.id.clone(),
                project_dir: ".".to_owned(),
                outputs: Vec::new(),
            })
            .chain(plan.tasks.iter().map(|task| observe::Observed {
                id: task.id.clone(),
                project_dir: task.cwd.clone(),
                outputs: task.outputs.clone(),
            }))
            .zip(&ready.tasks)
            // The id as the summary writes it, escaped for the terminal.
            .map(|(observed, prepared)| observe::Observed {
                id: prepared.id.clone(),
                ..observed
            })
            .collect();
        observe::Observer::new(
            &ready.root,
            tasks,
            options.observe_report.as_deref(),
            interrupted,
        )
    });
    let mut processes = Processes::new(
        &ready.tasks,
        &ready.forced,
        (sender, receiver),
        &output,
        options.kill_grace,
        ready.broker.as_ref(),
        observer,
    );
    // One task at a time, so that every change is the task's (`docs/observe.md`).
    let jobs = if options.observe {
        processes.say_line("codebase: --observe runs one task at a time\n".to_owned());
        1
    } else {
        jobs(options.jobs)
    };
    processes.set_reports(
        plan.builtins
            .iter()
            .map(|_| None)
            .chain(plan.tasks.iter().zip(ready.tasks.iter().skip(offset)).map(
                |(task, prepared)| {
                    reports::TaskReports::new(
                        prepared.id.clone(),
                        &task.cwd,
                        prepared.cwd.clone(),
                        &task.reports,
                    )
                },
            ))
            .collect(),
    );
    let scheduling = codebase_run::Options {
        jobs,
        on_failure: options.on_failure,
        kill_grace: options.kill_grace,
        record_events: false,
    };
    let (outcome, step_reports) = match run_steps(&tasks, &steps, &scheduling, &mut processes) {
        Ok(stepped) => (stepped.outcome, stepped.steps),
        Err(error) => {
            processes.finish(
                output::Stream::Err,
                format!("error: the plan cannot be run: {error}\n"),
            );
            return Err(ExitCode::from(1));
        }
    };
    let ids: Vec<String> = ready.tasks.iter().map(|t| t.id.clone()).collect();
    let mut ends = processes.take_ends().into_iter();
    let mut tests = processes.take_tests().into_iter();
    let seen: Vec<Seen> = plan
        .builtins
        .iter()
        .map(|builtin| (builtin.id.clone(), None, builtin.id.clone()))
        .chain(
            plan.tasks
                .iter()
                .map(|t| (t.id.clone(), Some(t.project.clone()), t.name.clone())),
        )
        .map(|(id, project, task)| Seen {
            id,
            project,
            task,
            ends: ends.next().unwrap_or_default(),
            tests: tests.next().flatten(),
        })
        .collect();
    if let Some(file) = &options.json {
        write_json(
            &mut processes,
            file,
            &options.targets,
            &seen,
            &outcome,
            &step_reports,
        );
    }
    let mut text = summary_steps(&ids, &step_reports, &outcome);
    if options.annotate {
        text.push_str(&annotations(&ids, &tasks, &seen, &outcome));
    }
    // After the last task: the report of observe, written, then its lines after the summary.
    if let Some(observer) = processes.take_observer() {
        let report = observer.finish();
        if let Some(path) = &options.observe_report
            && let Some(line) = observe::write_report(path, &report)
        {
            processes.say_line(line);
        }
        text.push_str(&report.text());
    }
    // Queued after every line of the finished tasks. While it waits for an output nobody
    // reads, a Ctrl-C, SIGTERM or SIGHUP ends Codebase at once with the run's own code.
    processes.finish(output::Stream::Out, text);
    Ok(ExitCode::from(outcome.exit_code()))
}

/// The steps of the plan for the scheduler (DEC-0057, MIS-0050): each holds the positions, in
/// the tasks given to it (built-in steps first), of the tasks it names, and the positions of
/// the steps it needs, which the plan lists before it. Empty for a plan with no step graph.
fn plan_steps(plan: &codebase_plan::Plan) -> Vec<Step> {
    let ids: Vec<&str> = plan
        .builtins
        .iter()
        .map(|b| b.id.as_str())
        .chain(plan.tasks.iter().map(|t| t.id.as_str()))
        .collect();
    plan.steps
        .iter()
        .enumerate()
        .map(|(index, step)| Step {
            workflow: step.workflow.clone(),
            id: step.id.clone(),
            gate: step.gate,
            tasks: step
                .tasks
                .iter()
                .filter_map(|id| ids.iter().position(|known| known == id))
                .collect(),
            needs: step
                .needs
                .iter()
                .filter_map(|need| {
                    plan.steps
                        .iter()
                        .take(index)
                        .position(|s| s.workflow == step.workflow && &s.id == need)
                })
                .collect(),
            skip: step.reason.map(|reason| match reason {
                codebase_plan::SkipReason::When => codebase_run::StepSkip::When,
                codebase_plan::SkipReason::Platform => codebase_run::StepSkip::Platform,
            }),
        })
        .collect()
}

/// `--annotate github` (MIS-0041): the workflow commands of the flaky tasks, in the order of
/// the summary, then of the flaky tests, in the order of each task's cases.
fn annotations(ids: &[String], tasks: &[Task], seen: &[Seen], outcome: &Outcome) -> String {
    let id = |index: usize| ids.get(index).map_or("?", String::as_str);
    let mut items: Vec<codebase_report::Flaky<'_>> = outcome
        .reports
        .iter()
        .enumerate()
        .filter(|(_, report)| report.state == State::Flaky)
        .map(|(index, report)| codebase_report::Flaky::Task {
            id: id(index),
            attempt: report.attempts,
            of: tasks
                .get(index)
                .map_or(report.attempts, |t| t.retries.saturating_add(1)),
        })
        .collect();
    // A test is named by its suites and its name, as `docs/run.md` says, escaped for the
    // terminal.
    let names: Vec<(usize, String)> = seen
        .iter()
        .enumerate()
        .filter_map(|(index, seen)| seen.tests.as_ref().map(|tests| (index, tests)))
        .flat_map(|(index, tests)| {
            tests
                .cases
                .iter()
                .filter(|case| case.outcome == TestOutcome::Flaky)
                .map(move |case| {
                    let mut parts: Vec<&str> = case.suites.iter().map(String::as_str).collect();
                    parts.push(&case.name);
                    (index, codebase_store::escape_control(&parts.join(" / ")))
                })
        })
        .collect();
    items.extend(
        names
            .iter()
            .map(|(index, test)| codebase_report::Flaky::Test {
                test,
                id: id(*index),
            }),
    );
    codebase_report::flaky_to_github(&items)
}

/// Writes the run's document atomically (`docs/store.md`); a failure is said on standard
/// error with its code, and changes neither the summary nor the exit code of the run.
fn write_json(
    processes: &mut Processes<'_>,
    file: &std::path::Path,
    targets: &[String],
    seen: &[Seen],
    outcome: &Outcome,
    steps: &[StepReport],
) {
    let text = to_json(&document_steps(targets, seen, outcome, steps));
    if let Err(error) = codebase_template::write_atomic(file, text.as_bytes()) {
        processes.say_line(format!(
            "codebase: error[{}]: the run cannot be written to `{}`: {error}; see docs/run.md\n",
            codebase_run::codes::RUN_JSON,
            codebase_store::escape_control(&file.to_string_lossy())
        ));
    }
}
