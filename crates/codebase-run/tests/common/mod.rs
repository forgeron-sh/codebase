//! A fake executor with a fake clock for the tests of persistent and exclusive tasks
//! (MIS-0121): an ordinary attempt lasts a scripted time, a service runs until it is stopped,
//! says when it is ready, and may exit by itself. Nothing here depends on the machine.
#![allow(dead_code)]

use std::collections::BTreeMap;

use codebase_run::{
    Event, Executor, Exit, Kind, Millis, OnFailure, Options, Outcome, Readiness, ReadyAnswer,
    State, Stop, Task, Wake, run,
};

/// What an attempt of a task does.
#[derive(Clone, Copy, Debug)]
pub enum Script {
    /// An ordinary attempt: lasts `duration`, then succeeds or fails.
    Run { duration: Millis, ok: bool },
    /// A service: ready `ready_after` after it starts (never when `None`), or failing to be
    /// ready with `ready_error`; exits by itself `exits_after` after it starts; ignores a
    /// termination request when `stubborn`.
    Service {
        ready_after: Option<Millis>,
        ready_error: Option<&'static str>,
        exits_after: Option<Millis>,
        stubborn: bool,
    },
}

pub const fn pass(duration: Millis) -> Script {
    Script::Run { duration, ok: true }
}

pub const fn fail(duration: Millis) -> Script {
    Script::Run {
        duration,
        ok: false,
    }
}

/// A service that is ready at once and never ends by itself.
pub const fn serving() -> Script {
    ready_after(0)
}

pub const fn ready_after(after: Millis) -> Script {
    Script::Service {
        ready_after: Some(after),
        ready_error: None,
        exits_after: None,
        stubborn: false,
    }
}

pub const fn never_ready() -> Script {
    Script::Service {
        ready_after: None,
        ready_error: None,
        exits_after: None,
        stubborn: false,
    }
}

pub const fn exits_after(after: Millis, exit_after: Millis) -> Script {
    Script::Service {
        ready_after: Some(after),
        ready_error: None,
        exits_after: Some(exit_after),
        stubborn: false,
    }
}

pub const fn not_ready_because(error: &'static str) -> Script {
    Script::Service {
        ready_after: Some(0),
        ready_error: Some(error),
        exits_after: None,
        stubborn: false,
    }
}

pub const fn stubborn(script: Script) -> Script {
    match script {
        Script::Service {
            ready_after,
            ready_error,
            exits_after,
            ..
        } => Script::Service {
            ready_after,
            ready_error,
            exits_after,
            stubborn: true,
        },
        run @ Script::Run { .. } => run,
    }
}

pub fn task(name: &str, needs: &[usize]) -> Task {
    Task {
        project: "p".to_owned(),
        name: name.to_owned(),
        needs: needs.to_vec(),
        cpus: 1,
        ..Task::default()
    }
}

pub fn service(name: &str, needs: &[usize], held: bool, ready: Readiness) -> Task {
    Task {
        kind: Kind::Service { held, ready },
        ..task(name, needs)
    }
}

pub fn exclusive(name: &str, needs: &[usize]) -> Task {
    Task {
        exclusive: true,
        ..task(name, needs)
    }
}

struct Proc {
    task: usize,
    cpus: u32,
    start: Millis,
    end: Option<Millis>,
    exit: Exit,
    script: Script,
}

pub struct Fake {
    pub now: Millis,
    jobs: u32,
    cpus: Vec<u32>,
    scripts: Vec<Vec<Script>>,
    procs: BTreeMap<u32, Proc>,
    next: u32,
    used: u32,
    /// Ctrl-C, at these times.
    pub interrupts: Vec<Millis>,
    delivered: usize,
    waits: u32,
    /// Everything that went wrong in the fake itself.
    pub violations: Vec<String>,
    /// Every start: the time, the task, the tasks that were running just before.
    pub starts: Vec<(Millis, usize, Vec<usize>)>,
    pub told: Vec<Event>,
}

impl Fake {
    pub fn new(tasks: &[Task], jobs: u32, scripts: Vec<Vec<Script>>) -> Self {
        Self {
            now: 0,
            jobs,
            cpus: tasks.iter().map(|t| t.cpus.max(1).min(jobs)).collect(),
            scripts,
            procs: BTreeMap::new(),
            next: 0,
            used: 0,
            interrupts: Vec::new(),
            delivered: 0,
            waits: 0,
            violations: Vec::new(),
            starts: Vec::new(),
            told: Vec::new(),
        }
    }

    fn script(&self, task: usize, attempt: u32) -> Script {
        let index = usize::try_from(attempt.saturating_sub(1)).unwrap_or(0);
        self.scripts
            .get(task)
            .and_then(|s| s.get(index).or_else(|| s.last()))
            .copied()
            .unwrap_or(pass(1))
    }

    fn ready_time(proc: &Proc) -> Option<Millis> {
        match proc.script {
            Script::Service { ready_after, .. } => ready_after.map(|a| proc.start + a),
            Script::Run { .. } => None,
        }
    }
}

impl Executor for Fake {
    type Handle = u32;

    fn now(&mut self) -> Millis {
        self.now
    }

    fn start(&mut self, task: usize, attempt: u32) -> Result<u32, String> {
        let script = self.script(task, attempt);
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
        let running: Vec<usize> = self.procs.values().map(|p| p.task).collect();
        self.starts.push((self.now, task, running));
        self.used = self.used.saturating_add(cpus);
        let (end, exit) = match script {
            Script::Run { duration, ok } => (
                Some(self.now + duration),
                if ok {
                    Exit::Success
                } else {
                    Exit::Failure("exit 1".to_owned())
                },
            ),
            Script::Service { exits_after, .. } => (
                exits_after.map(|a| self.now + a),
                Exit::Failure("exit 3".to_owned()),
            ),
        };
        self.next += 1;
        self.procs.insert(
            self.next,
            Proc {
                task,
                cpus,
                start: self.now,
                end,
                exit,
                script,
            },
        );
        Ok(self.next)
    }

    fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
        let ended = self
            .procs
            .get(handle)
            .is_some_and(|p| p.end.is_some_and(|end| end <= self.now));
        if !ended {
            return None;
        }
        let proc = self.procs.remove(handle)?;
        self.used -= proc.cpus;
        Some(proc.exit)
    }

    fn ready(&mut self, handle: &mut u32) -> ReadyAnswer {
        let now = self.now;
        let Some(proc) = self.procs.get(handle) else {
            return ReadyAnswer::Pending;
        };
        match (Self::ready_time(proc), proc.script) {
            (
                Some(at),
                Script::Service {
                    ready_error: Some(text),
                    ..
                },
            ) if at <= now => ReadyAnswer::Failed(text.to_owned()),
            (Some(at), _) if at <= now => ReadyAnswer::Ready,
            _ => ReadyAnswer::Pending,
        }
    }

    fn terminate(&mut self, handle: &mut u32, _why: Stop) {
        let now = self.now;
        if let Some(proc) = self.procs.get_mut(handle) {
            let ignored = matches!(proc.script, Script::Service { stubborn: true, .. });
            if !ignored {
                proc.end = Some(now);
                proc.exit = Exit::Failure("terminated".to_owned());
            }
        }
    }

    fn kill(&mut self, handle: &mut u32) {
        let now = self.now;
        if let Some(proc) = self.procs.get_mut(handle) {
            proc.end = Some(now);
            proc.exit = Exit::Failure("killed".to_owned());
        }
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        self.waits += 1;
        let now = self.now;
        let ends = self.procs.values().filter_map(|p| p.end);
        let readies = self
            .procs
            .values()
            .filter_map(Self::ready_time)
            .filter(|at| *at > now);
        let next_interrupt = self.interrupts.get(self.delivered).copied();
        let next = ends.chain(readies).chain(until).chain(next_interrupt).min();
        let Some(next) = next else {
            self.violations
                .push(format!("the scheduler waits forever at {now}"));
            return Wake { now, interrupts: 2 };
        };
        if self.waits > 10_000 {
            self.violations.push("the scheduler never ends".to_owned());
            return Wake { now, interrupts: 2 };
        }
        self.now = now.max(next);
        let mut count = 0;
        while self
            .interrupts
            .get(self.delivered)
            .is_some_and(|at| *at <= self.now)
        {
            self.delivered += 1;
            count += 1;
        }
        Wake {
            now: self.now,
            interrupts: count,
        }
    }

    fn event(&mut self, event: &Event) {
        self.told.push(event.clone());
    }
}

pub fn options(jobs: u32, on_failure: OnFailure) -> Options {
    Options {
        jobs,
        on_failure,
        kill_grace: 50,
        record_events: true,
    }
}

/// Runs the plan with `jobs` slots; the fake's own complaints are a failure of the test.
pub fn go(
    tasks: &[Task],
    jobs: u32,
    on_failure: OnFailure,
    fake: &mut Fake,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let outcome = run(tasks, &options(jobs, on_failure), fake)?;
    if !fake.violations.is_empty() {
        return Err(format!("the fake complains: {:?}", fake.violations).into());
    }
    Ok(outcome)
}

pub fn state(outcome: &Outcome, task: usize) -> Option<State> {
    outcome.reports.get(task).map(|r| r.state)
}

/// The event with a name, for the order of events: `started 0`, `ready 0`, `terminate 0`...
pub fn names(outcome: &Outcome) -> Vec<String> {
    outcome
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Started { task, at, .. } => Some(format!("started {task} @{at}")),
            Event::Ready { task, at } => Some(format!("ready {task} @{at}")),
            Event::Terminate { task, why, at } => Some(format!("terminate {task} {why:?} @{at}")),
            Event::Kill { task, at } => Some(format!("kill {task} @{at}")),
            Event::Finished { task, state, at } => Some(format!("finished {task} {state:?} @{at}")),
            Event::Ended { .. }
            | Event::Retry { .. }
            | Event::Interrupt { .. }
            | Event::StepFinished { .. } => None,
        })
        .collect()
}

pub fn start_time(fake: &Fake, task: usize) -> Option<Millis> {
    fake.starts
        .iter()
        .find(|(_, t, _)| *t == task)
        .map(|(at, _, _)| *at)
}
