//! Milestone J1 acceptance check (MIS-0026): the scheduler decides right.
//!
//! Every case runs the scheduler of `codebase-run` against a fake executor with a fake clock:
//! an attempt of a task lasts a scripted time and ends with a scripted exit, a termination
//! request or a kill ends it at once unless the script says it ignores that request, and Ctrl-C
//! arrives at scripted times. The fake checks the parallel bound at every start. Nothing here
//! depends on the machine or on time passing, so each sequence of events is exact.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_run::{
    AttemptEnd, Event, Executor, Exit, Millis, OnFailure, Options, Outcome, Skip, State, Stop,
    Task, Wake, run,
};

type Test = Result<(), Box<dyn Error>>;

/// One attempt of a task, as the fake plays it.
#[derive(Clone, Copy, Debug)]
struct Attempt {
    duration: Millis,
    ok: bool,
    ignore_term: bool,
    ignore_int: bool,
    start_error: bool,
}

const fn pass(duration: Millis) -> Attempt {
    Attempt {
        duration,
        ok: true,
        ignore_term: false,
        ignore_int: false,
        start_error: false,
    }
}

const fn fail(duration: Millis) -> Attempt {
    Attempt {
        ok: false,
        ..pass(duration)
    }
}

const fn stubborn(duration: Millis) -> Attempt {
    Attempt {
        ignore_term: true,
        ignore_int: true,
        ..pass(duration)
    }
}

struct Proc {
    task: usize,
    cpus: u32,
    end: Millis,
    exit: Exit,
    attempt: Attempt,
}

/// The fake executor.
struct Fake {
    now: Millis,
    jobs: u32,
    cpus: Vec<u32>,
    scripts: Vec<Vec<Attempt>>,
    procs: BTreeMap<u32, Proc>,
    next: u32,
    used: u32,
    max_used: u32,
    interrupts: Vec<Millis>,
    delivered: usize,
    violations: Vec<String>,
    /// For each start: the task, and the tasks running just before it.
    starts: Vec<(usize, BTreeSet<usize>)>,
    told: Vec<Event>,
}

impl Fake {
    fn new(tasks: &[Task], jobs: u32, scripts: Vec<Vec<Attempt>>) -> Self {
        Self {
            now: 0,
            jobs,
            cpus: tasks.iter().map(|t| t.cpus.max(1).min(jobs)).collect(),
            scripts,
            procs: BTreeMap::new(),
            next: 0,
            used: 0,
            max_used: 0,
            interrupts: Vec::new(),
            delivered: 0,
            violations: Vec::new(),
            starts: Vec::new(),
            told: Vec::new(),
        }
    }

    fn script(&self, task: usize, attempt: u32) -> Attempt {
        let script = self.scripts.get(task);
        let index = usize::try_from(attempt.saturating_sub(1)).unwrap_or(0);
        script
            .and_then(|s| s.get(index).or_else(|| s.last()))
            .copied()
            .unwrap_or(pass(1))
    }
}

impl Executor for Fake {
    type Handle = u32;

    fn now(&mut self) -> Millis {
        self.now
    }

    fn start(&mut self, task: usize, attempt: u32) -> Result<u32, String> {
        let script = self.script(task, attempt);
        if script.start_error {
            return Err("cannot be started".to_owned());
        }
        let cpus = self.cpus.get(task).copied().unwrap_or(1);
        if self
            .used
            .checked_add(cpus)
            .is_none_or(|total| total > self.jobs)
        {
            self.violations.push(format!(
                "task {task} took {cpus} slots with {} of {} in use",
                self.used, self.jobs
            ));
        }
        let running: BTreeSet<usize> = self.procs.values().map(|p| p.task).collect();
        self.starts.push((task, running));
        self.used = self.used.saturating_add(cpus);
        self.max_used = self.max_used.max(self.used);
        let exit = if script.ok {
            Exit::Success
        } else {
            Exit::Failure("exit 1".to_owned())
        };
        self.next += 1;
        self.procs.insert(
            self.next,
            Proc {
                task,
                cpus,
                end: self.now + script.duration,
                exit,
                attempt: script,
            },
        );
        Ok(self.next)
    }

    fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
        let ended = self.procs.get(handle).is_some_and(|p| p.end <= self.now);
        if !ended {
            return None;
        }
        let proc = self.procs.remove(handle)?;
        self.used -= proc.cpus;
        Some(proc.exit)
    }

    fn terminate(&mut self, handle: &mut u32, why: Stop) {
        let now = self.now;
        if let Some(proc) = self.procs.get_mut(handle) {
            let ignored = match why {
                Stop::Interrupt => proc.attempt.ignore_int,
                Stop::Timeout | Stop::FailFast | Stop::Done => proc.attempt.ignore_term,
            };
            if !ignored {
                proc.end = now;
                proc.exit = Exit::Failure("terminated".to_owned());
            }
        }
    }

    fn kill(&mut self, handle: &mut u32) {
        let now = self.now;
        if let Some(proc) = self.procs.get_mut(handle) {
            proc.end = now;
            proc.exit = Exit::Failure("killed".to_owned());
        }
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        let next_end = self.procs.values().map(|p| p.end).min();
        let next_interrupt = self.interrupts.get(self.delivered).copied();
        let next = [until, next_end, next_interrupt]
            .into_iter()
            .flatten()
            .min();
        match next {
            Some(next) => self.now = self.now.max(next),
            None => {
                self.violations
                    .push(format!("the scheduler waits forever at {}", self.now));
                self.now += 1_000_000;
            }
        }
        let mut interrupts = 0;
        while self
            .interrupts
            .get(self.delivered)
            .is_some_and(|at| *at <= self.now)
        {
            self.delivered += 1;
            interrupts += 1;
        }
        Wake {
            now: self.now,
            interrupts,
        }
    }

    fn event(&mut self, event: &Event) {
        self.told.push(event.clone());
    }
}

/// A task `project#name` needing the tasks of `needs` (ids of earlier tasks).
fn graph(spec: &[(&str, &[&str])]) -> Vec<Task> {
    let ids: Vec<&str> = spec.iter().map(|(id, _)| *id).collect();
    spec.iter()
        .map(|(id, needs)| {
            let (project, name) = id.split_once('#').unwrap_or((id, ""));
            Task {
                project: project.to_owned(),
                name: name.to_owned(),
                needs: needs
                    .iter()
                    .filter_map(|need| ids.iter().position(|known| known == need))
                    .collect(),
                cpus: 1,
                retries: 0,
                timeout: None,
                ..Task::default()
            }
        })
        .collect()
}

fn options(jobs: u32, on_failure: OnFailure) -> Options {
    Options {
        jobs,
        on_failure,
        kill_grace: 50,
        record_events: true,
    }
}

fn id(tasks: &[Task], index: usize) -> String {
    tasks
        .get(index)
        .map(|t| format!("{}#{}", t.project, t.name))
        .unwrap_or_default()
}

fn started(tasks: &[Task], outcome: &Outcome) -> Vec<String> {
    outcome
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Started { task, .. } => Some(id(tasks, *task)),
            Event::Ended { .. }
            | Event::Retry { .. }
            | Event::Terminate { .. }
            | Event::Kill { .. }
            | Event::Ready { .. }
            | Event::Interrupt { .. }
            | Event::Finished { .. }
            | Event::StepFinished { .. } => None,
        })
        .collect()
}

fn state(outcome: &Outcome, task: usize) -> Option<State> {
    outcome.reports.get(task).map(|r| r.state)
}

fn checked(fake: &Fake) -> Test {
    if fake.violations.is_empty() {
        Ok(())
    } else {
        Err(fake.violations.join("; ").into())
    }
}

/// The graph of the golden `tests/expect/run/critical-path.txt`: `core#build` heads the
/// longest chain (core, lib, web build, web test, web deploy), `lib#build` the next one.
const CRITICAL: &[(&str, &[&str])] = &[
    ("packages/core#build", &[]),
    ("packages/core#test", &["packages/core#build"]),
    ("packages/lib#build", &["packages/core#build"]),
    ("apps/web#build", &["packages/lib#build"]),
    ("apps/web#test", &["apps/web#build"]),
    ("apps/web#deploy", &["apps/web#test"]),
    ("apps/docs#build", &[]),
    ("apps/api#build", &["packages/lib#build"]),
    ("apps/api#lint", &[]),
];

#[test]
fn the_start_order_is_the_critical_path_order_of_the_golden() -> Test {
    let tasks = graph(CRITICAL);
    let mut fake = Fake::new(&tasks, 1, vec![vec![pass(10)]; tasks.len()]);
    let outcome = run(&tasks, &options(1, OnFailure::Stop), &mut fake)?;
    let golden = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/expect/run/critical-path.txt"),
    )?
    .replace("\r\n", "\n");
    let expected: Vec<&str> = golden.lines().collect();
    assert_eq!(started(&tasks, &outcome), expected);
    assert_eq!(outcome.exit_code(), 0);
    // The executor is told every event, in the order of the outcome.
    assert_eq!(fake.told, outcome.events);
    checked(&fake)
}

#[test]
fn the_parallel_bound_and_the_cpus_are_never_exceeded() -> Test {
    let mut tasks = graph(&[
        ("a#t", &[]),
        ("b#t", &[]),
        ("c#t", &[]),
        ("d#t", &[]),
        ("e#t", &["a#t"]),
        ("f#t", &[]),
        ("g#t", &[]),
    ]);
    for (task, cpus) in tasks.iter_mut().zip([2, 1, 3, 1, 2, 1, 1]) {
        task.cpus = cpus;
    }
    let scripts = vec![
        vec![pass(30)],
        vec![pass(10)],
        vec![pass(20)],
        vec![pass(50)],
        vec![pass(10)],
        vec![pass(5)],
        vec![pass(15)],
    ];
    let mut fake = Fake::new(&tasks, 3, scripts);
    let outcome = run(&tasks, &options(3, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    assert_eq!(fake.starts.len(), tasks.len());
    assert_eq!(fake.max_used, 3, "the slots are used");
    assert!(
        fake.starts.iter().any(|(_, running)| running.len() >= 2),
        "tasks run in parallel"
    );
    assert!(
        outcome
            .reports
            .iter()
            .all(|r| r.state == State::Ok && r.attempts == 1)
    );
    // With one slot, one task at a time, whatever the cpus.
    let mut fake = Fake::new(&tasks, 1, vec![vec![pass(10)]; tasks.len()]);
    let outcome = run(&tasks, &options(1, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    assert!(fake.starts.iter().all(|(_, running)| running.is_empty()));
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_task_needing_more_cpus_than_jobs_runs_alone() -> Test {
    let mut tasks = graph(&[("a#small", &[]), ("b#big", &[]), ("c#small", &[])]);
    if let Some(big) = tasks.get_mut(1) {
        big.cpus = 8;
    }
    let scripts = vec![vec![pass(10)], vec![pass(10)], vec![pass(10)]];
    let mut fake = Fake::new(&tasks, 2, scripts);
    let outcome = run(&tasks, &options(2, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    let big = fake
        .starts
        .iter()
        .position(|(task, _)| *task == 1)
        .ok_or("the big task never started")?;
    let (_, before) = fake.starts.get(big).ok_or("no start")?;
    assert!(before.is_empty(), "the big task starts alone: {before:?}");
    // Nothing starts while it runs: its start and its end are the same instant for the others.
    let starts: Vec<(usize, Millis)> = outcome
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Started { task, at, .. } => Some((*task, *at)),
            Event::Ended { .. }
            | Event::Retry { .. }
            | Event::Terminate { .. }
            | Event::Kill { .. }
            | Event::Ready { .. }
            | Event::Interrupt { .. }
            | Event::Finished { .. }
            | Event::StepFinished { .. } => None,
        })
        .collect();
    let big_at = starts
        .iter()
        .find(|(t, _)| *t == 1)
        .map(|(_, at)| *at)
        .ok_or("no start")?;
    assert!(
        starts
            .iter()
            .all(|(t, at)| *t == 1 || *at <= big_at.saturating_sub(10) || *at >= big_at + 10),
        "{starts:?}"
    );
    Ok(())
}

/// `a` fails at 10 while `b` runs to 30; `c` waits for a slot; `d` needs `a`, `e` needs `d`.
const FAILURE: &[(&str, &[&str])] = &[
    ("p#a", &[]),
    ("p#b", &[]),
    ("p#c", &[]),
    ("p#d", &["p#a"]),
    ("p#e", &["p#d"]),
];

fn failure_scripts() -> Vec<Vec<Attempt>> {
    vec![
        vec![fail(10)],
        vec![pass(30)],
        vec![pass(10)],
        vec![pass(10)],
        vec![pass(10)],
    ]
}

#[test]
fn a_failure_stops_new_starts_by_default_and_the_running_ones_finish() -> Test {
    let tasks = graph(FAILURE);
    let mut fake = Fake::new(&tasks, 2, failure_scripts());
    let outcome = run(&tasks, &options(2, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Ok),
        "the running task finishes"
    );
    assert_eq!(
        state(&outcome, 2),
        Some(State::Skipped(Skip::AfterFailure { by: 0 }))
    );
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert_eq!(
        state(&outcome, 4),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert!(
        outcome
            .events
            .iter()
            .all(|e| !matches!(e, Event::Started { at, .. } if *at >= 10)),
        "nothing starts after the failure: {:?}",
        outcome.events
    );
    assert_eq!(
        outcome.reports.first().and_then(|r| r.failure.clone()),
        Some(AttemptEnd::Failed("exit 1".to_owned()))
    );
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn continue_runs_the_independent_branches_and_skips_only_the_dependants() -> Test {
    let tasks = graph(FAILURE);
    let mut fake = Fake::new(&tasks, 2, failure_scripts());
    let outcome = run(&tasks, &options(2, OnFailure::Continue), &mut fake)?;
    checked(&fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert_eq!(
        state(&outcome, 2),
        Some(State::Ok),
        "an independent task runs"
    );
    // The dependants name the task that blocked them, also through a skipped task.
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert_eq!(
        state(&outcome, 4),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert_eq!(started(&tasks, &outcome), ["p#a", "p#b", "p#c"]);
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn fail_fast_terminates_the_running_tasks_and_kills_after_the_grace() -> Test {
    let tasks = graph(&[("p#a", &[]), ("p#b", &[]), ("p#c", &[]), ("p#d", &[])]);
    let scripts = vec![
        vec![fail(10)],
        vec![pass(100)],
        vec![stubborn(1000)],
        vec![pass(10)],
    ];
    let mut fake = Fake::new(&tasks, 3, scripts);
    let outcome = run(&tasks, &options(3, OnFailure::FailFast), &mut fake)?;
    checked(&fake)?;
    let events = &outcome.events;
    assert!(events.contains(&Event::Terminate {
        task: 1,
        why: Stop::FailFast,
        at: 10
    }));
    assert!(events.contains(&Event::Terminate {
        task: 2,
        why: Stop::FailFast,
        at: 10
    }));
    // `b` honours the request; `c` ignores it and is killed after the grace.
    assert!(!events.contains(&Event::Kill { task: 1, at: 60 }));
    assert!(events.contains(&Event::Kill { task: 2, at: 60 }));
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(state(&outcome, 1), Some(State::Interrupted));
    assert_eq!(state(&outcome, 2), Some(State::Interrupted));
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::AfterFailure { by: 0 }))
    );
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn retries_give_flaky_for_fail_then_pass_and_failed_after_the_last_attempt() -> Test {
    let mut tasks = graph(&[("p#flaky", &[]), ("p#broken", &[])]);
    for task in &mut tasks {
        task.retries = 2;
    }
    let scripts = vec![vec![fail(10), pass(10)], vec![fail(10)]];
    let mut fake = Fake::new(&tasks, 2, scripts);
    let outcome = run(&tasks, &options(2, OnFailure::Continue), &mut fake)?;
    checked(&fake)?;
    let flaky = outcome.reports.first().ok_or("no report")?;
    assert_eq!((flaky.state, flaky.attempts), (State::Flaky, 2));
    let broken = outcome.reports.get(1).ok_or("no report")?;
    assert_eq!((broken.state, broken.attempts), (State::Failed, 3));
    // A retry is never silent: attempt 2 of 3, then 3 of 3; and it is immediate.
    let retries: Vec<&Event> = outcome
        .events
        .iter()
        .filter(|e| matches!(e, Event::Retry { .. }))
        .collect();
    assert_eq!(
        retries,
        [
            &Event::Retry {
                task: 0,
                next: 2,
                of: 3,
                at: 10
            },
            &Event::Retry {
                task: 1,
                next: 2,
                of: 3,
                at: 10
            },
            &Event::Retry {
                task: 1,
                next: 3,
                of: 3,
                at: 20
            },
        ]
    );
    assert_eq!(outcome.exit_code(), 1);
    // A flaky task alone: the run succeeds.
    let alone = graph(&[("p#flaky", &[])]);
    let mut alone = alone;
    if let Some(task) = alone.first_mut() {
        task.retries = 1;
    }
    let mut fake = Fake::new(&alone, 1, vec![vec![fail(10), pass(10)]]);
    let outcome = run(&alone, &options(1, OnFailure::Stop), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Flaky));
    assert_eq!(outcome.exit_code(), 0);
    // A task that cannot be started has failed its attempt, and is retried like any other.
    let start_error = Attempt {
        start_error: true,
        ..pass(10)
    };
    let mut fake = Fake::new(&alone, 1, vec![vec![start_error, pass(10)]]);
    let outcome = run(&alone, &options(1, OnFailure::Stop), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Flaky));
    assert!(outcome.events.contains(&Event::Ended {
        task: 0,
        attempt: 1,
        end: AttemptEnd::NotStarted("cannot be started".to_owned()),
        at: 0
    }));
    Ok(())
}

#[test]
fn a_timeout_asks_for_termination_then_kills_after_the_grace() -> Test {
    let mut tasks = graph(&[("p#stubborn", &[]), ("p#polite", &[]), ("p#again", &[])]);
    for task in &mut tasks {
        task.timeout = Some(100);
    }
    if let Some(again) = tasks.get_mut(2) {
        again.retries = 1;
    }
    let scripts = vec![
        vec![stubborn(1000)],
        vec![pass(1000)],
        vec![pass(1000), pass(10)],
    ];
    let mut fake = Fake::new(&tasks, 3, scripts);
    let outcome = run(&tasks, &options(3, OnFailure::Continue), &mut fake)?;
    checked(&fake)?;
    let of = |task: usize| -> Vec<Event> {
        outcome
            .events
            .iter()
            .filter(|e| match e {
                Event::Started { task: t, .. }
                | Event::Ended { task: t, .. }
                | Event::Retry { task: t, .. }
                | Event::Terminate { task: t, .. }
                | Event::Kill { task: t, .. }
                | Event::Ready { task: t, .. }
                | Event::Finished { task: t, .. } => *t == task,
                Event::Interrupt { .. } | Event::StepFinished { .. } => false,
            })
            .cloned()
            .collect()
    };
    assert_eq!(
        of(0),
        [
            Event::Started {
                task: 0,
                attempt: 1,
                at: 0
            },
            Event::Terminate {
                task: 0,
                why: Stop::Timeout,
                at: 100
            },
            Event::Kill { task: 0, at: 150 },
            Event::Ended {
                task: 0,
                attempt: 1,
                end: AttemptEnd::TimedOut,
                at: 150
            },
            Event::Finished {
                task: 0,
                state: State::TimedOut,
                at: 150
            },
        ]
    );
    assert_eq!(
        of(1),
        [
            Event::Started {
                task: 1,
                attempt: 1,
                at: 0
            },
            Event::Terminate {
                task: 1,
                why: Stop::Timeout,
                at: 100
            },
            Event::Ended {
                task: 1,
                attempt: 1,
                end: AttemptEnd::TimedOut,
                at: 100
            },
            Event::Finished {
                task: 1,
                state: State::TimedOut,
                at: 100
            },
        ]
    );
    // A timeout is a failure of the attempt: the retry passes, the task is flaky.
    assert_eq!(state(&outcome, 2), Some(State::Flaky));
    assert_eq!(outcome.reports.get(2).map(|r| r.duration), Some(110));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn ctrl_c_stops_scheduling_terminates_and_a_second_one_kills() -> Test {
    let tasks = graph(&[
        ("p#polite", &[]),
        ("p#stubborn", &[]),
        ("p#waiting", &[]),
        ("p#after", &["p#polite"]),
    ]);
    let scripts = vec![
        vec![pass(1000)],
        vec![stubborn(1000)],
        vec![pass(10)],
        vec![pass(10)],
    ];
    let mut fake = Fake::new(&tasks, 2, scripts);
    fake.interrupts = vec![20, 40];
    let outcome = run(&tasks, &options(2, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    let events = &outcome.events;
    for expected in [
        Event::Interrupt { count: 1, at: 20 },
        Event::Terminate {
            task: 0,
            why: Stop::Interrupt,
            at: 20,
        },
        Event::Terminate {
            task: 1,
            why: Stop::Interrupt,
            at: 20,
        },
        Event::Interrupt { count: 2, at: 40 },
        Event::Kill { task: 1, at: 40 },
    ] {
        assert!(events.contains(&expected), "{expected:?} in {events:?}");
    }
    // No kill before the second Ctrl-C, whatever the grace: the first one waits.
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Kill { at, .. } if *at < 40))
    );
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(state(&outcome, 1), Some(State::Interrupted));
    assert_eq!(
        state(&outcome, 2),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    assert!(outcome.interrupted);
    assert_eq!(outcome.exit_code(), 130);
    // One Ctrl-C and tasks that honour it: no kill at all.
    let mut fake = Fake::new(&tasks, 2, vec![vec![pass(1000)]; tasks.len()]);
    fake.interrupts = vec![20];
    let outcome = run(&tasks, &options(2, OnFailure::Stop), &mut fake)?;
    assert!(
        !outcome
            .events
            .iter()
            .any(|e| matches!(e, Event::Kill { .. }))
    );
    assert_eq!(outcome.exit_code(), 130);
    Ok(())
}

#[test]
fn the_same_input_gives_the_same_event_sequence() -> Test {
    let mut tasks = graph(CRITICAL);
    for (index, task) in tasks.iter_mut().enumerate() {
        task.retries = u32::from(index % 3 == 0);
        task.timeout = Some(70);
        task.cpus = u32::try_from(index % 2 + 1)?;
    }
    let scripts: Vec<Vec<Attempt>> = (0..tasks.len())
        .map(|index| match index % 4 {
            0 => vec![fail(5), pass(20)],
            1 => vec![pass(30)],
            2 => vec![stubborn(500)],
            _ => vec![pass(15)],
        })
        .collect();
    let play = |on_failure| -> Result<Outcome, Box<dyn Error>> {
        let mut fake = Fake::new(&tasks, 3, scripts.clone());
        fake.interrupts = vec![400];
        let outcome = run(&tasks, &options(3, on_failure), &mut fake)?;
        checked(&fake)?;
        Ok(outcome)
    };
    for on_failure in [OnFailure::Stop, OnFailure::Continue, OnFailure::FailFast] {
        let first = play(on_failure)?;
        let second = play(on_failure)?;
        assert!(!first.events.is_empty());
        assert_eq!(first, second);
    }
    Ok(())
}

#[test]
fn a_task_that_needs_a_later_task_is_refused() {
    let mut tasks = graph(&[("p#a", &[]), ("p#b", &[])]);
    if let Some(first) = tasks.first_mut() {
        first.needs = vec![1];
    }
    let mut fake = Fake::new(&tasks, 1, vec![]);
    let refused = run(&tasks, &options(1, OnFailure::Stop), &mut fake);
    assert!(refused.is_err());
    assert!(fake.starts.is_empty());
}

#[test]
fn the_slot_arithmetic_does_not_overflow() -> Test {
    let mut tasks = graph(&[("p#a-first", &[]), ("p#big", &[])]);
    if let Some(big) = tasks.get_mut(1) {
        big.cpus = u32::MAX;
    }
    let mut fake = Fake::new(&tasks, u32::MAX, vec![vec![pass(10)], vec![pass(10)]]);
    let outcome = run(&tasks, &options(u32::MAX, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    assert_eq!(started(&tasks, &outcome), ["p#a-first", "p#big"]);
    let (_, before) = fake.starts.get(1).ok_or("no second start")?;
    assert!(before.is_empty(), "the big task started beside {before:?}");
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn ctrl_c_stops_the_retries_of_a_task_that_cannot_start_and_they_are_spaced() -> Test {
    let mut tasks = graph(&[("p#never", &[])]);
    if let Some(task) = tasks.first_mut() {
        task.retries = 1_000;
    }
    let start_error = Attempt {
        start_error: true,
        ..pass(10)
    };
    let mut fake = Fake::new(&tasks, 1, vec![vec![start_error]]);
    fake.interrupts = vec![250];
    let outcome = run(&tasks, &options(1, OnFailure::Stop), &mut fake)?;
    checked(&fake)?;
    let ends: Vec<Millis> = outcome
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Ended { at, .. } => Some(*at),
            Event::Started { .. }
            | Event::Retry { .. }
            | Event::Terminate { .. }
            | Event::Kill { .. }
            | Event::Ready { .. }
            | Event::Interrupt { .. }
            | Event::Finished { .. }
            | Event::StepFinished { .. } => None,
        })
        .collect();
    assert!(ends.len() < 10, "{} attempts before the Ctrl-C", ends.len());
    assert!(ends.iter().all(|at| *at <= 250), "{ends:?}");
    assert!(
        ends.windows(2).all(|w| matches!(w, [a, b] if a < b)),
        "the attempts are spaced: {ends:?}"
    );
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(outcome.exit_code(), 130);
    Ok(())
}

#[test]
fn a_retry_is_announced_only_when_it_runs() -> Test {
    let mut tasks = graph(&[("p#never", &[])]);
    if let Some(task) = tasks.first_mut() {
        task.retries = 10;
    }
    let start_error = Attempt {
        start_error: true,
        ..pass(10)
    };
    let mut fake = Fake::new(&tasks, 1, vec![vec![start_error]]);
    fake.interrupts = vec![250];
    let outcome = run(&tasks, &options(1, OnFailure::Stop), &mut fake)?;
    let mut attempts_ended = Vec::new();
    let mut announced = Vec::new();
    for event in &outcome.events {
        match event {
            Event::Ended { attempt, .. } => attempts_ended.push(*attempt),
            Event::Retry { next, .. } => announced.push(*next),
            Event::Started { .. }
            | Event::Terminate { .. }
            | Event::Kill { .. }
            | Event::Ready { .. }
            | Event::Interrupt { .. }
            | Event::Finished { .. }
            | Event::StepFinished { .. } => {}
        }
    }
    // Every attempt announced is one that was made: attempts 2.. of those that ended.
    let made: Vec<u32> = attempts_ended.iter().copied().filter(|a| *a > 1).collect();
    assert_eq!(announced, made, "{:?}", outcome.events);
    Ok(())
}
