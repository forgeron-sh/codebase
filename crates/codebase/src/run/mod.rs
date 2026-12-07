//! `codebase run <target>... [--jobs N] [--continue] [--fail-fast] [--kill-grace <duration>]
//! [--platform <id>] [--affected --base <rev>] [--json <file>] [--annotate github]
//! [--observe [--observe-report <file>]]` (MIS-0026, MIS-0039, MIS-0041, MIS-0042): runs the tasks of the plan of the targets (`codebase plan`,
//! a workflow expanded into its steps, its built-in steps run as tasks: MIS-0033) on this machine, in the order of the graph, in parallel up to a bound, each with a strict
//! environment and the PATH of `codebase exec`. The local cache (`docs/cache.md`) is off unless asked for; with it a hit starts no process.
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

mod cache;
mod checks;
pub(crate) mod engine;
mod observe;
mod output;
mod prepare;
mod probe;
mod process;
mod remote;
mod reports;
mod services;
mod steps;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use codebase_run::document::{Seen, TestOutcome, document_steps, to_json};
use codebase_run::{
    Millis, OnFailure, Outcome, State, Step, Task, parse_duration, run_steps, summary_steps,
};
use codebase_tools::Platform;

use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT};
use output::{LiveStyle, Output};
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
    /// `--cache` (`Some(true)`) or `--no-cache` (`Some(false)`); `None` leaves it to
    /// `[cache] enabled` of `$CODEBASE_HOME/config.toml`, on when it says nothing (MIS-0061).
    pub(crate) cache: Option<bool>,
    /// `--no-remote`: the remote cache is not used for this run (MIS-0070).
    pub(crate) no_remote: bool,
    /// `--summarize`: after the summary, one line for each task that missed or was not cached,
    /// saying why (MIS-0056). Needs the cache.
    pub(crate) summarize: bool,
    /// The hidden `--cache-home <dir>`: the home whose `cache/` is the store of this run, instead
    /// of `$CODEBASE_HOME`. `cache verify` re-runs a task against an empty store of its own.
    pub(crate) cache_home: Option<PathBuf>,
    /// `--observe-report <file>`, relative to the current directory.
    pub(crate) observe_report: Option<PathBuf>,
    /// `--json <file>`: where the run's `codebase-run/1` document is written (MIS-0041).
    pub(crate) json: Option<PathBuf>,
    /// `--annotate github`: the flaky tasks and tests as workflow commands after the summary.
    pub(crate) annotate: bool,
    /// `--plain`: no live block of steps, even on a terminal (MIS-0052).
    pub(crate) plain: bool,
    /// `--report-md <file>`: the final block as Markdown, appended to the file.
    pub(crate) report_md: Option<PathBuf>,
    /// `--checks github`: one completed check run per step instance.
    pub(crate) checks: bool,
}

/// What to print for a `[cache]` table of `config.toml` that this version does not read
/// (CBK-0537), for the commands of the cache (`cache gc`, MIS-0056).
pub(crate) fn config_error(error: &codebase_broker::BrokerError) -> String {
    crate::tool_common::rendered(&prepare::broker_diagnostic(error))
}

/// The most bytes of Markdown one run appends: below the 1 MiB a step summary may hold (F11 of
/// `research/github-reporting-limits.md`), so that other steps of the job have room too.
const REPORT_MD_LIMIT: usize = 1_000_000;

/// The limit of `--report-md`; a debug build reads `CODEBASE_TEST_REPORT_MD_LIMIT`, so that a
/// small one can be tested.
fn report_md_limit() -> usize {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("CODEBASE_TEST_REPORT_MD_LIMIT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
    {
        return limit;
    }
    REPORT_MD_LIMIT
}

/// Whether standard output is taken for a terminal: it is one, or a debug build is told so for
/// its tests (`CODEBASE_TEST_TERMINAL=1`).
fn terminal() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var("CODEBASE_TEST_TERMINAL").is_ok_and(|value| value == "1") {
        return true;
    }
    std::io::stdout().is_terminal()
}

/// How the live block is drawn, or `None` when the run is not in live mode: standard output is a
/// terminal, the system is Unix, `TERM` is set and not `dumb`, and `--plain` is not given.
fn live_style(plain: bool) -> Option<LiveStyle> {
    if plain || !cfg!(unix) || !terminal() {
        return None;
    }
    if !std::env::var("TERM").is_ok_and(|term| !term.is_empty() && term != "dumb") {
        return None;
    }
    let width = std::env::var("COLUMNS")
        .ok()
        .and_then(|columns| columns.trim().parse::<usize>().ok())
        .filter(|columns| *columns > 0)
        .unwrap_or(80);
    // The rows, as the columns: `LINES`, else a fixed 24 (MIS-0065).
    let rows = std::env::var("LINES")
        .ok()
        .and_then(|lines| lines.trim().parse::<usize>().ok())
        .filter(|lines| *lines > 0)
        .unwrap_or(24);
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
    let forced =
        std::env::var("CLICOLOR_FORCE").is_ok_and(|value| !value.is_empty() && value != "0");
    Some(LiveStyle {
        width,
        rows,
        colour: forced || !set("NO_COLOR"),
    })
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
    let (plan, contract, workspace) =
        crate::plan::build_with_workspace(&targets, options.base.as_deref(), options.platform)?;
    let ready = prepare::prepare(&plan, &contract, options.platform)?;
    // The config of each engine task (MIS-0100), written before any task starts.
    if let Err(problem) = engine::write_configs(&plan, &ready.root) {
        crate::print::stderr(&format!(
            "error: {}\n",
            codebase_store::escape_control(&problem)
        ));
        return Err(ExitCode::from(EXIT_ENVIRONMENT));
    }
    // The built-in steps first, in the order of `prepare`: they have no project and no
    // `needs`, and nothing needs them; the positions of the tasks follow them.
    let offset = plan.builtins.len();
    let held = services::held(&plan, &workspace, &targets);
    let mut tasks = Vec::with_capacity(offset + plan.tasks.len());
    for builtin in &plan.builtins {
        tasks.push(Task {
            project: String::new(),
            name: builtin.id.clone(),
            needs: Vec::new(),
            cpus: 1,
            retries: 0,
            timeout: None,
            ..Task::default()
        });
    }
    for (position, task) in plan.tasks.iter().enumerate() {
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
        let service = ready
            .tasks
            .get(offset + position)
            .and_then(|p| p.service.as_ref());
        let kind = match service {
            Some(service) => codebase_run::Kind::Service {
                held: held.get(position).copied().unwrap_or(false),
                ready: if service.spec == probe::Spec::default() {
                    codebase_run::Readiness::AtStart
                } else {
                    codebase_run::Readiness::Probe {
                        timeout: service.timeout,
                    }
                },
            },
            None => codebase_run::Kind::Ordinary,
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
            kind,
            // The terminal is the task's alone (MIS-0123).
            exclusive: task.interactive == Some(true),
        });
    }
    // One task at a time with `--observe`, so that every change is the task's.
    let jobs = if options.observe {
        1
    } else {
        jobs(options.jobs)
    };
    if let Some((id, services, needed)) = services::starved(&plan, jobs) {
        crate::print::stderr(&crate::tool_common::rendered(
            &codebase_tools::Diagnostic::new(
                codebase_run::codes::NO_SLOT,
                format!(
                    "`{}` needs {} ({} slots with its own) and `--jobs` is {jobs}",
                    codebase_store::escape_control(&id),
                    services
                        .iter()
                        .map(|s| format!("`{}`", codebase_store::escape_control(s)))
                        .collect::<Vec<_>>()
                        .join(", "),
                    needed
                ),
                "a service keeps its slots until the tasks that need it have ended, so the task would wait for a slot for ever",
                "raise `--jobs` to at least the slots of the services it needs plus its own, or lower their `resources.cpus`",
                "codebase.toml",
                "needs",
                None,
            ),
        ));
        return Err(ExitCode::from(1));
    }
    let mut steps = plan_steps(&plan.steps, &plan);
    // A workflow of strings is reported as checks only when asked (MIS-0060): its steps are
    // given to the scheduler after those of the plan, with no `needs`, so that they order
    // nothing, and nothing of them is printed or written but the Markdown and the check runs.
    let graph_steps = steps.len();
    let strings = if options.report_md.is_some() || options.checks {
        codebase_plan::string_steps(&plan, &contract)
    } else {
        Vec::new()
    };
    let live = if steps.is_empty() {
        None
    } else {
        live_style(options.plain)
    };
    let output = Output::start(live).map_err(|error| {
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
    // Read by `--checks github` too, between two requests (MIS-0060).
    let posting_stop = Arc::clone(&interrupted);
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
    if let Some((cache, lines)) = cache_for(options, &plan, &contract, &workspace, &ready)? {
        for line in lines {
            processes.say_line(line);
        }
        processes.set_cache(cache);
    }
    if options.observe {
        processes.say_line("codebase: --observe runs one task at a time\n".to_owned());
    }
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
    if !steps.is_empty() {
        processes.set_tracker(steps::Tracker::new(
            steps.clone(),
            plan.steps
                .iter()
                .map(|step| step.matrix.get("platform").cloned().unwrap_or_default())
                .collect(),
            ready.tasks.iter().map(|t| t.id.clone()).collect(),
            live.is_none(),
        ));
    }
    steps.extend(plan_steps(&strings, &plan));
    processes.set_engines(
        plan.builtins
            .iter()
            .map(|_| false)
            .chain(plan.tasks.iter().map(|task| task.engine.is_some()))
            .collect(),
    );
    let scheduling = codebase_run::Options {
        jobs,
        on_failure: options.on_failure,
        kill_grace: options.kill_grace,
        record_events: false,
    };
    let (outcome, step_reports, string_reports) =
        match run_steps(&tasks, &steps, &scheduling, &mut processes) {
            Ok(mut stepped) => {
                let strings = stepped
                    .steps
                    .split_off(graph_steps.min(stepped.steps.len()));
                (stepped.outcome, stepped.steps, strings)
            }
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
    // The builtin steps first, as the tasks of the document.
    let ready_ms = processes.take_ready_ms();
    let (cache_results, cache_lines) = match processes.take_cache() {
        Some((results, lines)) => (Some(results), lines),
        None => (None, Vec::new()),
    };
    for line in cache_lines {
        processes.say_line(line);
    }
    // What the engines said, read from the logs of the last attempt (or of the hit).
    let said = engine::report(
        &plan,
        &contract,
        &ready.root,
        offset,
        processes.take_engine_logs(),
    );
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
    // The workflow as checks: the model of what the steps became.
    let instances = processes
        .take_tracker()
        .map(|tracker| tracker.instances())
        .unwrap_or_default();
    // What `--report-md` and `--checks github` report: the steps of the plan and those of the
    // workflows of strings, in the order of the plan's targets (MIS-0065), not the graph steps
    // first.
    let mut reported = instances.clone();
    reported.extend(steps::string_instances(&string_reports, &outcome, &ids));
    let order = in_the_order_of_the_targets(&reported, &plan.targets);
    let ordered: Vec<_> = order
        .iter()
        .filter_map(|at| reported.get(*at).cloned())
        .collect();
    let posted = if options.checks && ordered.is_empty() {
        processes.say_line(checks::nothing());
        None
    } else if options.checks {
        let posted = checks::post(&ordered, &posting_stop);
        for line in posted.lines {
            processes.say_line(line);
        }
        // Back to the order of the plan's steps, which the run JSON follows.
        let mut flags = vec![false; reported.len()];
        for (slot, at) in order.iter().enumerate() {
            if let (Some(flag), Some(sent)) = (flags.get_mut(*at), posted.instances.get(slot)) {
                *flag = *sent;
            }
        }
        Some(flags)
    } else {
        None
    };
    if let Some(file) = &options.json {
        let titles: Vec<String> = instances
            .iter()
            .map(|instance| codebase_report::steps::phrase(instance, 0))
            .collect();
        let mut document = document_steps(&options.targets, &seen, &outcome, &step_reports);
        document.set_step_titles(&titles);
        if let Some(results) = &cache_results {
            document.set_cache(results);
        }
        document.set_ready_ms(&ready_ms);
        if let Some(posted) = &posted {
            document.set_step_posted(posted);
        }
        if said.diagnostics.iter().any(|found| !found.is_empty()) {
            let mut all = vec![Vec::new(); offset];
            all.extend(said.diagnostics.iter().cloned());
            document.set_diagnostics(all);
        }
        write_json(&mut processes, file, &document);
    }
    if let Some(file) = &options.report_md
        && !ordered.is_empty()
    {
        append_markdown(&mut processes, file, &ordered);
    }
    let mut text = summary_steps(&ids, &step_reports, &outcome);
    if options.summarize
        && let Some(results) = &cache_results
    {
        text.push_str(&cache::summarize(&ids, results));
    }
    if !said.text.is_empty() {
        text.push('\n');
        text.push_str(&said.text);
    }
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
    // The last thing written: the final block of the steps of a workflow.
    if !instances.is_empty() {
        text.push_str(&codebase_report::steps::final_block(&instances));
    }
    // Queued after every line of the finished tasks. While it waits for an output nobody
    // reads, a Ctrl-C, SIGTERM or SIGHUP ends Codebase at once with the run's own code.
    processes.finish(output::Stream::Out, text);
    Ok(ExitCode::from(outcome.exit_code()))
}

/// The positions of `instances` in the order of the workflows among the plan's `targets`, each
/// workflow's own order kept (a workflow that is no target, which cannot happen, goes last).
fn in_the_order_of_the_targets(
    instances: &[codebase_report::steps::Instance],
    targets: &[String],
) -> Vec<usize> {
    let rank = |workflow: &str| {
        targets
            .iter()
            .position(|target| target == workflow)
            .unwrap_or(usize::MAX)
    };
    let mut order: Vec<usize> = (0..instances.len()).collect();
    order.sort_by_key(|at| instances.get(*at).map_or(usize::MAX, |i| rank(&i.workflow)));
    order
}

/// The local task cache of the run (MIS-0055), and the lines to say about it first: `None` when
/// the cache is off. It is on by default (MIS-0061, DEC-0066). The repository turns it off for
/// every run with `[cache] enabled = false` in its contract or a layer, `--cache` included
/// (`--cache-home`, the internal flag of `cache verify`, excepted). Otherwise `--cache` and
/// `--no-cache` decide, and without a flag `[cache] enabled` of `$CODEBASE_HOME/config.toml`
/// does; the file is not read when a flag decides. A home that cannot be found or a store that
/// cannot be used does not stop the run: it goes on without the cache and says so.
fn cache_for<'a>(
    options: &Options,
    plan: &'a codebase_plan::Plan,
    contract: &'a codebase_model::contract::Contract,
    workspace: &'a codebase_model::Workspace,
    ready: &prepare::Ready,
) -> Result<Option<(cache::Cache<'a>, Vec<String>)>, ExitCode> {
    let repository_off = options.cache_home.is_none()
        && contract.cache.as_ref().and_then(|c| c.enabled) == Some(false);
    let found_home = codebase_store::home_from_env(None);
    let off: Option<(&str, Option<String>)> = if repository_off {
        // Said only when `--cache` asked for what the repository refuses.
        let line = (options.cache == Some(true)).then(|| cache::REPOSITORY_OFF_LINE.to_owned());
        Some((cache::off_reason::REPOSITORY, line))
    } else {
        match options.cache {
            Some(true) => None,
            Some(false) => Some((cache::off_reason::FLAG, None)),
            None => match &found_home {
                Err(error) => Some((
                    cache::off_reason::NO_HOME,
                    Some(format!(
                        "codebase: the task cache is off for this run: {}\n",
                        error.diagnostic().what
                    )),
                )),
                Ok(path) => {
                    let enabled = codebase_broker::Config::load_for_cache(path)
                        .map_err(|error| {
                            crate::print::stderr(&crate::tool_common::rendered(
                                &prepare::broker_diagnostic(&error),
                            ));
                            ExitCode::from(EXIT_CONTRACT)
                        })?
                        .cache_enabled()
                        .unwrap_or(true);
                    (!enabled).then_some((cache::off_reason::MACHINE, None))
                }
            },
        }
    };
    if let Some((reason, line)) = off {
        if options.summarize {
            crate::print::stderr(&format!(
                "error: --summarize says why the task cache missed, and the cache is off: {reason} (docs/cache.md)\n"
            ));
            return Err(ExitCode::from(EXIT_CONTRACT));
        }
        if let Some(line) = line {
            crate::print::stderr(&line);
        }
        return Ok(None);
    }
    let home = || match &found_home {
        Ok(path) => Ok(path.clone()),
        Err(error) => {
            crate::print::stderr(&crate::tool_common::rendered(
                &crate::exec::store_diagnostic(error),
            ));
            Err(ExitCode::from(EXIT_ENVIRONMENT))
        }
    };
    let home = match &options.cache_home {
        Some(path) => path.clone(),
        None => home()?,
    };
    let count = ready.tasks.len();
    if options.observe {
        return Ok(Some((
            cache::Cache::observed(count),
            vec![cache::OBSERVE_LINE.to_owned()],
        )));
    }
    let platform = crate::exec::platform_or_fail(options.platform)?;
    let (toolchain, _) = crate::explain::toolchain_identity(platform)?;
    let mut said: Vec<String> = Vec::new();
    let inputs = cache::Inputs {
        root: ready.root.clone(),
        home: home.clone(),
        platform,
        contract,
        workspace,
        toolchain,
        tasks: &plan.tasks,
        offset: plan.builtins.len(),
        ids: ready.tasks.iter().map(|task| task.id.clone()).collect(),
        remote: remote_level(options, &home, &ready.root, &mut said)?,
    };
    let mut start = vec![cache::ON_LINE.to_owned()];
    start.append(&mut said);
    Ok(Some(match cache::Cache::open(inputs) {
        Ok(cache) => (cache, start),
        Err(line) => (
            cache::Cache::off(count, "the store cannot be used"),
            vec![line],
        ),
    }))
}

/// The remote level of the run (MIS-0070): `None` without a `[remote]` table in the machine's
/// `config.toml`, with `--no-remote`, and for `cache verify`; a line is added to `said` when it
/// is on, or when it is configured and cannot be made.
fn remote_level(
    options: &Options,
    home: &std::path::Path,
    root: &std::path::Path,
    said: &mut Vec<String>,
) -> Result<Option<remote::Level>, ExitCode> {
    if options.no_remote || options.cache_home.is_some() {
        return Ok(None);
    }
    let config = codebase_broker::Config::load_for_remote(home).map_err(|error| {
        crate::print::stderr(&crate::tool_common::rendered(&prepare::broker_diagnostic(
            &error,
        )));
        ExitCode::from(EXIT_CONTRACT)
    })?;
    let Some(table) = config.remote() else {
        return Ok(None);
    };
    let env = |name: &str| std::env::var(name).ok();
    let branch = || {
        codebase_vcs::head_branch(root)
            .ok()
            .filter(|name| !name.is_empty())
    };
    let trust = remote::trust(table, remote::current_ref(&env, &branch).as_deref());
    match remote::Level::from_config(table, &env, &trust) {
        Ok(level) => {
            said.push(level.start_line(&trust));
            Ok(Some(level))
        }
        Err(line) => {
            said.push(line);
            Ok(None)
        }
    }
}

/// The steps `of` the plan for the scheduler (DEC-0057, MIS-0050): each holds the positions,
/// in the tasks given to it (built-in steps first), of the tasks it names, and the positions of
/// the steps it needs, which `of` lists before it. Empty for a plan with no step graph; `of` is
/// the plan's `steps`, or the steps of its workflows of strings (MIS-0060).
fn plan_steps(of: &[codebase_plan::PlanStep], plan: &codebase_plan::Plan) -> Vec<Step> {
    let ids: Vec<&str> = plan
        .builtins
        .iter()
        .map(|b| b.id.as_str())
        .chain(plan.tasks.iter().map(|t| t.id.as_str()))
        .collect();
    of.iter()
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
                    of.iter()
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
    document: &codebase_run::document::RunDocument,
) {
    let text = to_json(document);
    if let Err(error) = codebase_template::write_atomic(file, text.as_bytes()) {
        processes.say_line(format!(
            "codebase: error[{}]: the run cannot be written to `{}`: {error}; see docs/run.md\n",
            codebase_run::codes::RUN_JSON,
            codebase_store::escape_control(&file.to_string_lossy())
        ));
    }
}

/// `--report-md` (MIS-0052): appends the Markdown of the final block to `file`, created when
/// absent. A failure is one warning with its code, and changes nothing else.
fn append_markdown(
    processes: &mut Processes<'_>,
    file: &std::path::Path,
    instances: &[codebase_report::steps::Instance],
) {
    use std::io::{Read, Seek, SeekFrom, Write};
    let text = codebase_report::steps::markdown(instances, report_md_limit());
    // A file shared with other steps may end in the middle of a line: the heading starts on a
    // line of its own. The last byte is read through a separate read-only open, whose failure
    // (a write-only file, a device with no end such as `/dev/null`) means "no last byte"
    // (MIS-0060): the file itself is opened for appending only.
    let mut last = [b'\n'];
    if let Ok(mut read) = std::fs::File::open(file)
        && read.seek(SeekFrom::End(-1)).is_ok()
        && read.read_exact(&mut last).is_err()
    {
        last = [b'\n'];
    }
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut open| {
            if last != [b'\n'] {
                open.write_all(b"\n")?;
            }
            open.write_all(text.as_bytes())
        });
    if let Err(error) = written {
        processes.say_line(format!(
            "codebase: warning[{}]: the report cannot be appended to `{}`: {error}; see docs/run.md\n",
            codebase_report::codes::REPORT_MD,
            codebase_store::escape_control(&file.to_string_lossy())
        ));
    }
}
