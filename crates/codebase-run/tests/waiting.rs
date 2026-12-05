//! Milestone J3 acceptance check (MIS-0027): the scheduler's `waiting` state, deterministically.
//!
//! A fake executor with a fake clock plays the slots of the machine-wide classes: a class may be
//! held by another process until a scripted time, and the fake's own tasks hold one slot per
//! class from their admission until they are told they finished, as the binary does (its slot
//! is kept across retries). Nothing here depends on the machine or on time passing.

use std::collections::BTreeMap;

use codebase_run::{
    Admission, AttemptEnd, Event, Executor, Exit, Millis, OnFailure, Options, Outcome, Skip, State,
    Stop, Task, Wake, run, summary,
};

/// One attempt: how long it lasts and whether it passes.
#[derive(Clone, Copy)]
struct Attempt {
    duration: Millis,
    ok: bool,
}

const fn pass(duration: Millis) -> Attempt {
    Attempt { duration, ok: true }
}

const fn fail(duration: Millis) -> Attempt {
    Attempt {
        duration,
        ok: false,
    }
}

struct Proc {
    end: Millis,
    ok: bool,
    cpus: u32,
}

#[derive(Default)]
struct Fake {
    now: Millis,
    jobs: u32,
    cpus: Vec<u32>,
    classes: Vec<Option<&'static str>>,
    /// Held by another process until then.
    busy_until: BTreeMap<&'static str, Millis>,
    /// The task of this run that holds each class.
    held: BTreeMap<&'static str, usize>,
    refuse: Vec<usize>,
    scripts: Vec<Vec<Attempt>>,
    procs: BTreeMap<u32, Proc>,
    next: u32,
    used: u32,
    interrupts: Vec<Millis>,
    delivered: usize,
    violations: Vec<String>,
    admits: Vec<(usize, u32, Millis)>,
    waiting: Vec<(usize, String, String, Millis, Millis)>,
    starts: Vec<(usize, u32, Millis)>,
    waits: Vec<(Millis, Option<Millis>)>,
}

impl Fake {
    fn new(tasks: &[Task], classes: &[Option<&'static str>], jobs: u32) -> Self {
        Self {
            jobs,
            cpus: tasks.iter().map(|t| t.cpus.max(1).min(jobs)).collect(),
            classes: classes.to_vec(),
            scripts: vec![vec![pass(100)]; tasks.len()],
            ..Self::default()
        }
    }
}

impl Executor for Fake {
    type Handle = u32;

    fn now(&mut self) -> Millis {
        self.now
    }

    fn admit(&mut self, task: usize, attempt: u32) -> Admission {
        self.admits.push((task, attempt, self.now));
        if self.refuse.contains(&task) {
            return Admission::Refused("the slot file cannot be opened".to_owned());
        }
        let Some(class) = self.classes.get(task).copied().flatten() else {
            return Admission::Granted;
        };
        if let Some(holder) = self.held.get(class) {
            if *holder == task {
                return Admission::Granted;
            }
            return Admission::Waiting {
                class: class.to_owned(),
                holder: format!("held by task {holder}"),
            };
        }
        if self
            .busy_until
            .get(class)
            .is_some_and(|until| self.now < *until)
        {
            return Admission::Waiting {
                class: class.to_owned(),
                holder: "held by another process".to_owned(),
            };
        }
        self.held.insert(class, task);
        Admission::Granted
    }

    fn start(&mut self, task: usize, attempt: u32) -> Result<u32, String> {
        let cpus = self.cpus.get(task).copied().unwrap_or(1);
        if self.used + cpus > self.jobs {
            self.violations.push(format!(
                "task {task} took {cpus} slots with {} of {} in use",
                self.used, self.jobs
            ));
        }
        if let Some(class) = self.classes.get(task).copied().flatten()
            && self.held.get(class) != Some(&task)
        {
            self.violations
                .push(format!("task {task} started without the slot of {class}"));
        }
        self.used += cpus;
        let index = usize::try_from(attempt - 1).unwrap_or(0);
        let script = self
            .scripts
            .get(task)
            .and_then(|s| s.get(index).or_else(|| s.last()))
            .copied()
            .unwrap_or(pass(100));
        self.starts.push((task, attempt, self.now));
        self.next += 1;
        self.procs.insert(
            self.next,
            Proc {
                end: self.now + script.duration,
                ok: script.ok,
                cpus,
            },
        );
        Ok(self.next)
    }

    fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
        if self.procs.get(handle).is_none_or(|p| p.end > self.now) {
            return None;
        }
        let proc = self.procs.remove(handle)?;
        self.used -= proc.cpus;
        Some(if proc.ok {
            Exit::Success
        } else {
            Exit::Failure("exit 1".to_owned())
        })
    }

    fn terminate(&mut self, handle: &mut u32, _why: Stop) {
        let now = self.now;
        if let Some(proc) = self.procs.get_mut(handle) {
            proc.end = now;
            proc.ok = false;
        }
    }

    fn kill(&mut self, handle: &mut u32) {
        self.terminate(handle, Stop::Interrupt);
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        // A scheduler that waits again and again spins: said, and the run interrupted twice so
        // that the test ends instead of filling the memory.
        if self.waits.len() > 100_000 {
            self.violations
                .push(format!("the scheduler spins at {}", self.now));
            self.waits.clear();
            return Wake {
                now: self.now,
                interrupts: 2,
            };
        }
        self.waits.push((self.now, until));
        let next_end = self.procs.values().map(|p| p.end).min();
        let next_interrupt = self.interrupts.get(self.delivered).copied();
        match [until, next_end, next_interrupt]
            .into_iter()
            .flatten()
            .min()
        {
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
        if let Event::Finished { task, .. } = event {
            self.held.retain(|_, holder| holder != task);
        }
    }

    fn waiting(&mut self, task: usize, class: &str, holder: &str, waited: Millis) {
        self.waiting
            .push((task, class.to_owned(), holder.to_owned(), waited, self.now));
    }
}

fn tasks(ids: &[&str]) -> Vec<Task> {
    ids.iter()
        .map(|id| {
            let (project, name) = id.split_once('#').unwrap_or((id, ""));
            Task {
                project: project.to_owned(),
                name: name.to_owned(),
                needs: Vec::new(),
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

fn go(tasks: &[Task], fake: &mut Fake, on_failure: OnFailure) -> Outcome {
    let result = run(tasks, &options(fake.jobs, on_failure), fake);
    assert!(result.is_ok(), "{result:?}");
    let outcome = result.unwrap_or(Outcome {
        reports: Vec::new(),
        interrupted: false,
        events: Vec::new(),
    });
    assert_eq!(fake.violations, Vec::<String>::new());
    outcome
}

fn state(outcome: &Outcome, task: usize) -> Option<State> {
    outcome.reports.get(task).map(|r| r.state)
}

fn finished_at(outcome: &Outcome, task: usize) -> Option<Millis> {
    outcome.events.iter().find_map(|event| match event {
        Event::Finished { task: t, at, .. } if *t == task => Some(*at),
        Event::Started { .. }
        | Event::Ended { .. }
        | Event::Retry { .. }
        | Event::Terminate { .. }
        | Event::Kill { .. }
        | Event::Ready { .. }
        | Event::Interrupt { .. }
        | Event::Finished { .. }
        | Event::StepFinished { .. } => None,
    })
}

#[test]
fn a_waiting_task_is_asked_again_every_200_ms_and_starts_when_admitted() {
    let plan = tasks(&["a#heavy"]);
    let mut fake = Fake::new(&plan, &[Some("heavy")], 4);
    fake.busy_until.insert("heavy", 1_000);
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    let asked: Vec<Millis> = fake.admits.iter().map(|(_, _, at)| *at).collect();
    assert_eq!(asked, [0, 200, 400, 600, 800, 1_000]);
    assert_eq!(fake.starts, [(0, 1, 1_000)]);
    let report = outcome.reports.first().cloned().unwrap_or_else(|| panic!());
    assert_eq!(report.state, State::Ok);
    assert_eq!(report.attempts, 1);
    // The duration is the run's, the wait is apart.
    assert_eq!(report.duration, 100);
    assert_eq!(report.waited, 1_000);
    assert_eq!(report.waiting_for.as_deref(), Some("heavy"));
    // While it waits, the scheduler never waits without a bound, nor longer than 200 ms.
    for (at, until) in fake.waits.iter().filter(|(at, _)| *at < 1_000) {
        assert!(
            until.is_some_and(|until| until <= at + 200),
            "at {at}: {until:?}"
        );
    }
}

#[test]
fn the_waiting_message_is_told_when_it_starts_waiting_and_every_30_s() {
    let plan = tasks(&["a#heavy"]);
    let mut fake = Fake::new(&plan, &[Some("heavy")], 1);
    fake.busy_until.insert("heavy", 65_000);
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    let told: Vec<(usize, &str, &str, Millis, Millis)> = fake
        .waiting
        .iter()
        .map(|(t, c, h, w, at)| (*t, c.as_str(), h.as_str(), *w, *at))
        .collect();
    assert_eq!(
        told,
        [
            (0, "heavy", "held by another process", 0, 0),
            (0, "heavy", "held by another process", 30_000, 30_000),
            (0, "heavy", "held by another process", 60_000, 60_000),
        ]
    );
    assert_eq!(state(&outcome, 0), Some(State::Ok));
    assert_eq!(outcome.reports.first().map(|r| r.waited), Some(65_000));
}

#[test]
fn a_waiting_task_does_not_hold_its_cpu_slots() {
    // One slot of `--jobs`: the first task in the order waits for its class, the second runs.
    let plan = tasks(&["a#heavy", "b#free"]);
    let mut fake = Fake::new(&plan, &[Some("heavy"), None], 1);
    fake.busy_until.insert("heavy", 1_000);
    fake.scripts = vec![vec![pass(100)], vec![pass(500)]];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    // The free task starts at once; the waiting one once its class is free, within one poll
    // (it is asked when the free task ends, at 500, then every 200 ms: 700, 900, 1 100).
    assert_eq!(fake.starts, [(1, 1, 0), (0, 1, 1_100)]);
    assert_eq!(state(&outcome, 0), Some(State::Ok));
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    // The task of no class was not delayed and did not wait.
    assert_eq!(outcome.reports.get(1).map(|r| r.waited), Some(0));
    assert_eq!(
        outcome.reports.get(1).map(|r| r.waiting_for.clone()),
        Some(None)
    );
}

#[test]
fn a_waiting_tasks_timeout_starts_when_it_runs() {
    let mut plan = tasks(&["a#heavy"]);
    if let Some(task) = plan.first_mut() {
        task.timeout = Some(300);
    }
    let mut fake = Fake::new(&plan, &[Some("heavy")], 1);
    fake.busy_until.insert("heavy", 1_000);
    fake.scripts = vec![vec![pass(200)]];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(state(&outcome, 0), Some(State::Ok));
    assert!(
        !outcome
            .events
            .iter()
            .any(|e| matches!(e, Event::Terminate { .. }))
    );
}

#[test]
fn a_failure_elsewhere_stops_a_waiting_task_at_once() {
    let plan = tasks(&["a#heavy", "b#bad"]);
    let mut fake = Fake::new(&plan, &[Some("heavy"), None], 4);
    fake.busy_until.insert("heavy", 100_000);
    fake.scripts = vec![vec![pass(100)], vec![fail(500)]];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(
        state(&outcome, 0),
        Some(State::Skipped(Skip::AfterFailure { by: 1 }))
    );
    assert_eq!(finished_at(&outcome, 0), Some(500));
    let report = outcome.reports.first().cloned().unwrap_or_else(|| panic!());
    assert_eq!(report.attempts, 0);
    assert_eq!(report.waited, 500);
    assert_eq!(report.waiting_for.as_deref(), Some("heavy"));
    assert!(fake.starts.iter().all(|(task, _, _)| *task != 0));
    assert_eq!(outcome.exit_code(), 1);
}

#[test]
fn fail_fast_stops_a_waiting_task_at_once() {
    let plan = tasks(&["a#heavy", "b#long", "c#bad"]);
    let mut fake = Fake::new(&plan, &[Some("heavy"), None, None], 4);
    fake.busy_until.insert("heavy", 100_000);
    fake.scripts = vec![vec![pass(100)], vec![pass(50_000)], vec![fail(500)]];
    let outcome = go(&plan, &mut fake, OnFailure::FailFast);
    assert_eq!(
        state(&outcome, 0),
        Some(State::Skipped(Skip::AfterFailure { by: 2 }))
    );
    assert_eq!(finished_at(&outcome, 0), Some(500));
    assert_eq!(state(&outcome, 1), Some(State::Interrupted));
    assert_eq!(state(&outcome, 2), Some(State::Failed));
}

#[test]
fn ctrl_c_stops_a_waiting_task_at_once() {
    let plan = tasks(&["a#heavy"]);
    let mut fake = Fake::new(&plan, &[Some("heavy")], 1);
    fake.busy_until.insert("heavy", 100_000);
    fake.interrupts = vec![700];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(
        state(&outcome, 0),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    assert_eq!(finished_at(&outcome, 0), Some(700));
    assert_eq!(outcome.exit_code(), 130);
    assert!(fake.starts.is_empty());
}

#[test]
fn with_continue_a_failure_elsewhere_does_not_stop_a_waiting_task() {
    let plan = tasks(&["a#heavy", "b#bad"]);
    let mut fake = Fake::new(&plan, &[Some("heavy"), None], 4);
    fake.busy_until.insert("heavy", 1_000);
    fake.scripts = vec![vec![pass(100)], vec![fail(500)]];
    let outcome = go(&plan, &mut fake, OnFailure::Continue);
    assert_eq!(state(&outcome, 0), Some(State::Ok));
    assert_eq!(fake.starts.first(), Some(&(1, 1, 0)));
    assert!(fake.starts.contains(&(0, 1, 1_000)));
}

#[test]
fn two_tasks_of_a_class_take_turns_and_a_retry_is_admitted_while_its_slot_is_kept() {
    let mut plan = tasks(&["a#heavy", "b#heavy"]);
    if let Some(task) = plan.first_mut() {
        task.retries = 1;
    }
    let mut fake = Fake::new(&plan, &[Some("heavy"), Some("heavy")], 2);
    fake.scripts = vec![vec![fail(100), pass(100)], vec![pass(100)]];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(fake.starts, [(0, 1, 0), (0, 2, 100), (1, 1, 200)]);
    // The retry was asked for too, and granted: the executor keeps the slot of a task until
    // it is told the task finished.
    assert!(fake.admits.contains(&(0, 2, 100)));
    assert_eq!(state(&outcome, 0), Some(State::Flaky));
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert_eq!(
        fake.waiting.first().map(|w| (w.0, w.2.as_str())),
        Some((1, "held by task 0"))
    );
}

#[test]
fn a_refused_admission_fails_the_attempt_as_a_start_that_failed() {
    let plan = tasks(&["a#heavy"]);
    let mut fake = Fake::new(&plan, &[Some("heavy")], 1);
    fake.refuse = vec![0];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(
        outcome.reports.first().and_then(|r| r.failure.clone()),
        Some(AttemptEnd::NotStarted(
            "the slot file cannot be opened".to_owned()
        ))
    );
    assert!(fake.starts.is_empty());
}

#[test]
fn the_summary_says_how_long_a_task_waited_and_why_a_waiting_task_did_not_start() {
    let ids = [
        "a#heavy".to_owned(),
        "b#heavy".to_owned(),
        "c#bad".to_owned(),
    ];
    // a waits 1 s then runs; c fails at 1.5 s while b waits for a.
    let plan = tasks(&["a#heavy", "b#heavy", "c#bad"]);
    let mut fake = Fake::new(&plan, &[Some("heavy"), Some("heavy"), None], 4);
    fake.busy_until.insert("heavy", 1_000);
    fake.scripts = vec![vec![pass(2_000)], vec![pass(100)], vec![fail(1_500)]];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(
        summary(&ids, &outcome),
        "ok          a#heavy  1 attempt, waited 1.0s for slot heavy  2.0s\n\
         skipped     b#heavy  not started: c#bad failed while waiting for slot heavy  0.0s\n\
         failed      c#bad  1 attempt: exit 1  1.5s\n\
         3 tasks: 1 ok, 0 flaky, 1 failed, 0 timed out, 1 skipped, 0 interrupted\n"
    );
    let plan = tasks(&["a#heavy"]);
    let mut fake = Fake::new(&plan, &[Some("heavy")], 1);
    fake.busy_until.insert("heavy", 100_000);
    fake.interrupts = vec![300];
    let outcome = go(&plan, &mut fake, OnFailure::Stop);
    assert_eq!(
        summary(&ids, &outcome),
        "skipped     a#heavy  not started: interrupted while waiting for slot heavy  0.0s\n\
         1 task: 0 ok, 0 flaky, 0 failed, 0 timed out, 1 skipped, 0 interrupted\n\
         interrupted: Ctrl-C stopped the run\n"
    );
}
