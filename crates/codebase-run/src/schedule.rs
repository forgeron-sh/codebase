//! The scheduler (design/06 sections 3 and 11): a loop that starts the ready tasks while slots
//! are free, waits, then handles the Ctrl-C, the timeouts, the kills and the attempts that
//! ended, in that order and each in the order of the plan, so that the same input always gives
//! the same events.

use std::cmp::Ordering;

use crate::types::{
    Admission, AttemptEnd, Blocker, Event, Executor, Exit, Kind, Millis, OnFailure, Options,
    Outcome, PlanError, Readiness, ReadyAnswer, Report, Skip, State, Step, StepOutcome, StepReport,
    StepSkip, StepState, Stop, Task,
};

/// A task that has started and not finished.
struct Running<H> {
    task: usize,
    handle: H,
    attempt: u32,
    /// The slots it holds, across its attempts.
    slots: u32,
    /// When the current attempt's timeout elapses.
    deadline: Option<Millis>,
    /// Why it was asked to stop, if it was.
    stop: Option<Stop>,
    /// When it is killed if it is still running.
    kill_at: Option<Millis>,
    killed: bool,
    /// A service (DEC-0080): it does not end by itself, and is not retried.
    service: bool,
    /// A service that is ready: the tasks that need it may start.
    ready: bool,
    /// Why the executor said the service cannot become ready: it ends failed, with this text.
    failure: Option<String>,
}

/// A retry of a task whose attempt could not be started, due at `at`: spaced out, so that a
/// start that keeps failing neither spins nor misses a Ctrl-C.
struct Pending {
    task: usize,
    attempt: u32,
    of: u32,
    slots: u32,
    at: Millis,
}

/// A task that waits for a slot of its machine-wide class, without its slots of `jobs`: asked
/// again at `next_try`.
struct Queued {
    task: usize,
    attempt: u32,
    class: String,
    /// When it started waiting.
    since: Millis,
    next_try: Millis,
    /// When the executor is told again that it still waits.
    next_say: Millis,
}

/// How often a task waiting for a slot of its class is asked again: a bounded poll, so that
/// the scheduler never blocks on another process.
const SLOT_POLL: Millis = 200;

/// How often the executor is told again that a task still waits.
const SAY_EVERY: Millis = 30_000;

/// The wait before the retry `attempt` of a start that failed: 100 ms, doubling, at most 5 s.
fn backoff(attempt: u32) -> Millis {
    let doublings = attempt.saturating_sub(2).min(6);
    (100_u64 << doublings).min(5_000)
}

/// What the scheduler knows of a step while the run goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Its tasks have not all ended, or a step it waits for has not.
    Pending,
    /// It has ended and counts as passed: the tasks waiting for it may start.
    Open,
    /// It can never be passed: a task of it failed, timed out or never starts, or a step it
    /// waits for can never be passed. The tasks waiting for it never start.
    Dead,
}

/// Where a task is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Waiting,
    /// Waiting for a slot of its class (in `queued`).
    Queued,
    Running,
    Done,
}

struct Scheduler<'a, E: Executor> {
    tasks: &'a [Task],
    steps: &'a [Step],
    /// For each task, the steps it belongs to.
    member_of: Vec<Vec<usize>>,
    /// For each task, the steps it waits for: those its steps need, each once.
    barriers: Vec<Vec<usize>>,
    /// For each step, the tasks of it that have not ended `ok` or `flaky`.
    remaining: Vec<usize>,
    /// For each step, whether a task of it can never pass.
    dead_task: Vec<bool>,
    status: Vec<Status>,
    /// For each step, whether its end was told to the executor (MIS-0052).
    announced: Vec<bool>,
    /// For each task, when its last attempt ended.
    last_end: Vec<Option<Millis>>,
    options: &'a Options,
    executor: &'a mut E,
    jobs: u32,
    /// For each task, the tasks that need it.
    dependants: Vec<Vec<usize>>,
    /// The position of each task in the order ready tasks are taken.
    rank: Vec<usize>,
    places: Vec<Place>,
    reports: Vec<Report>,
    first_start: Vec<Option<Millis>>,
    /// For each task, whether the executor was asked to restore it (once, when it was ready).
    asked: Vec<bool>,
    /// Sorted by task.
    running: Vec<Running<E::Handle>>,
    /// Sorted by task.
    pending: Vec<Pending>,
    /// Sorted by task.
    queued: Vec<Queued>,
    used: u32,
    now: Millis,
    first_failure: Option<usize>,
    fail_fast: bool,
    interrupts: u32,
    events: Vec<Event>,
}

/// Runs `tasks`, in the order of the plan, through `executor`.
///
/// # Errors
///
/// A task that needs a task that does not come before it in the plan: nothing is started.
pub fn run<E: Executor>(
    tasks: &[Task],
    options: &Options,
    executor: &mut E,
) -> Result<Outcome, PlanError> {
    run_steps(tasks, &[], options, executor).map(|stepped| stepped.outcome)
}

/// Runs `tasks` and the barriers of `steps` (DEC-0057) through `executor`: no task of a step
/// starts before every step it needs has ended and passed, and a task that never starts for
/// that reason is skipped, blocked by the step. The steps are pure nodes: no process, no slot,
/// no time. With no steps this is [`run`].
///
/// # Errors
///
/// A task that needs a task that does not come before it in the plan, a step that needs a step
/// that does not come before it, or holds a task the plan lacks: nothing is started.
pub fn run_steps<E: Executor>(
    tasks: &[Task],
    steps: &[Step],
    options: &Options,
    executor: &mut E,
) -> Result<StepOutcome, PlanError> {
    let mut dependants = vec![Vec::new(); tasks.len()];
    for (index, task) in tasks.iter().enumerate() {
        for &need in &task.needs {
            match dependants.get_mut(need) {
                Some(list) if need < index => list.push(index),
                Some(_) | None => {
                    return Err(PlanError {
                        task: index,
                        need,
                        step: false,
                    });
                }
            }
        }
    }
    let mut member_of: Vec<Vec<usize>> = vec![Vec::new(); tasks.len()];
    let mut remaining = vec![0_usize; steps.len()];
    for (index, step) in steps.iter().enumerate() {
        if let Some(&need) = step.needs.iter().find(|need| **need >= index) {
            return Err(PlanError {
                task: index,
                need,
                step: true,
            });
        }
        for &task in &step.tasks {
            match member_of.get_mut(task) {
                Some(list) => {
                    if !list.contains(&index) {
                        list.push(index);
                        if let Some(count) = remaining.get_mut(index) {
                            *count += 1;
                        }
                    }
                }
                None => {
                    return Err(PlanError {
                        task: index,
                        need: task,
                        step: true,
                    });
                }
            }
        }
    }
    let barriers: Vec<Vec<usize>> = member_of
        .iter()
        .map(|of| {
            let mut waits: Vec<usize> = of
                .iter()
                .filter_map(|step| steps.get(*step))
                .flat_map(|step| step.needs.iter().copied())
                .collect();
            waits.sort_unstable();
            waits.dedup();
            waits
        })
        .collect();
    let rank = ranks(tasks, &dependants);
    let now = executor.now();
    let mut scheduler = Scheduler {
        tasks,
        steps,
        member_of,
        barriers,
        remaining,
        dead_task: vec![false; steps.len()],
        status: vec![Status::Pending; steps.len()],
        announced: vec![false; steps.len()],
        last_end: vec![None; tasks.len()],
        options,
        executor,
        jobs: options.jobs.max(1),
        dependants,
        rank,
        places: vec![Place::Waiting; tasks.len()],
        reports: vec![
            Report {
                state: State::Skipped(Skip::AfterInterrupt),
                attempts: 0,
                duration: 0,
                failure: None,
                waited: 0,
                waiting_for: None,
            };
            tasks.len()
        ],
        first_start: vec![None; tasks.len()],
        asked: vec![false; tasks.len()],
        running: Vec::new(),
        pending: Vec::new(),
        queued: Vec::new(),
        used: 0,
        now,
        first_failure: None,
        fail_fast: false,
        interrupts: 0,
        events: Vec::new(),
    };
    scheduler.refresh();
    scheduler.announce_steps();
    scheduler.run();
    let step_reports = scheduler.step_reports();
    Ok(StepOutcome {
        outcome: Outcome {
            reports: scheduler.reports,
            interrupted: scheduler.interrupts > 0,
            events: scheduler.events,
        },
        steps: step_reports,
    })
}

/// The position of each task in the order ready tasks are taken: the longest chain of
/// dependants below it first (counted in tasks: there is no history of durations yet), then
/// project, then name.
fn ranks(tasks: &[Task], dependants: &[Vec<usize>]) -> Vec<usize> {
    // Dependants come later in the plan, so a walk from the end sees them first.
    let mut chain = vec![1_usize; tasks.len()];
    for index in (0..tasks.len()).rev() {
        let below = dependants
            .get(index)
            .into_iter()
            .flatten()
            .filter_map(|d| chain.get(*d).copied())
            .max()
            .unwrap_or(0);
        if let Some(slot) = chain.get_mut(index) {
            *slot = below + 1;
        }
    }
    let key = |i: usize| {
        (
            chain.get(i).copied().unwrap_or(0),
            tasks.get(i).map(|t| (t.project.as_str(), t.name.as_str())),
        )
    };
    let mut order: Vec<usize> = (0..tasks.len()).collect();
    order.sort_by(|&a, &b| {
        let (chain_a, name_a) = key(a);
        let (chain_b, name_b) = key(b);
        chain_b
            .cmp(&chain_a)
            .then_with(|| name_a.cmp(&name_b))
            .then_with(|| a.cmp(&b))
    });
    let mut rank = vec![0; tasks.len()];
    for (position, task) in order.into_iter().enumerate() {
        if let Some(slot) = rank.get_mut(task) {
            *slot = position;
        }
    }
    rank
}

impl<E: Executor> Scheduler<'_, E> {
    fn emit(&mut self, event: Event) {
        self.executor.event(&event);
        if self.options.record_events {
            self.events.push(event);
        }
    }

    fn run(&mut self) {
        loop {
            self.start_ready();
            self.stop_queued();
            self.stop_idle_services();
            self.fail_stuck();
            self.stop_idle_services();
            if self.running.is_empty() && self.pending.is_empty() && self.queued.is_empty() {
                break;
            }
            let wake = self.executor.wait(self.next_deadline());
            self.now = self.now.max(wake.now);
            for _ in 0..wake.interrupts {
                self.interrupt();
            }
            self.check_ready();
            self.timeouts_and_kills();
            self.collect();
            self.start_pending();
        }
        self.finish_waiting();
    }

    /// New tasks may start: no Ctrl-C, and no failure unless `--continue`.
    fn may_start(&self) -> bool {
        self.interrupts == 0
            && (self.first_failure.is_none() || self.options.on_failure == OnFailure::Continue)
    }

    /// The slots of a task: `resources.cpus`, at least 1, at most `jobs`.
    fn slots(&self, task: usize) -> u32 {
        self.tasks
            .get(task)
            .map_or(1, |t| t.cpus.max(1))
            .min(self.jobs)
    }

    fn is_ready(&self, task: usize) -> bool {
        self.places.get(task) == Some(&Place::Waiting)
            && self.barriers.get(task).is_none_or(|waits| {
                waits
                    .iter()
                    .all(|s| self.status.get(*s) == Some(&Status::Open))
            })
            && self
                .tasks
                .get(task)
                .is_some_and(|t| t.needs.iter().all(|need| self.satisfied(*need)))
    }

    /// Whether the tasks that need `task` may start: it ended and passed, or it is a service
    /// that is ready and not being stopped.
    fn satisfied(&self, task: usize) -> bool {
        if self.places.get(task) == Some(&Place::Done) {
            return self
                .reports
                .get(task)
                .is_some_and(|report| report.state.passed());
        }
        self.running
            .iter()
            .any(|r| r.task == task && r.service && r.ready && r.stop.is_none())
    }

    /// The kind of a task: whether it is a service, and held.
    fn service_of(&self, task: usize) -> Option<(bool, Readiness)> {
        match self.tasks.get(task).map(|t| t.kind) {
            Some(Kind::Service { held, ready }) => Some((held, ready)),
            Some(Kind::Ordinary) | None => None,
        }
    }

    fn is_exclusive(&self, task: usize) -> bool {
        self.tasks.get(task).is_some_and(|t| t.exclusive)
    }

    /// Whether an exclusive task other than `except` has started and not ended, or waits for
    /// a retry or for a slot of its class: nothing else starts meanwhile.
    fn exclusive_active(&self, except: usize) -> bool {
        self.running
            .iter()
            .map(|r| r.task)
            .chain(self.pending.iter().map(|p| p.task))
            .chain(self.queued.iter().map(|q| q.task))
            .any(|task| task != except && self.is_exclusive(task))
    }

    /// Whether the exclusive task `task` may start: nothing runs, and no attempt waits for a
    /// retry or for a slot of its class. The services it needs may run: they stop only after
    /// it has ended.
    fn alone_for(&self, task: usize) -> bool {
        let needs = self.tasks.get(task).map(|t| t.needs.as_slice());
        self.pending.is_empty()
            && self.queued.iter().all(|q| q.task == task)
            && self
                .running
                .iter()
                .all(|r| r.service && needs.is_some_and(|needs| needs.contains(&r.task)))
    }

    /// Whether `task` waits for a slot of its class and is due to ask again.
    fn is_due(&self, task: usize) -> bool {
        self.places.get(task) == Some(&Place::Queued)
            && self
                .queued
                .iter()
                .any(|q| q.task == task && q.next_try <= self.now)
    }

    /// Starts the ready tasks in their order while their slots are free, with the tasks waiting
    /// for a slot of their class that are due to ask again. The first one that does not fit
    /// waits for its slots, and no task behind it passes it: a task that needs every slot is
    /// not starved by smaller ones. A task whose class has no free slot gives its slots back
    /// and waits: the next ones may pass it.
    fn start_ready(&mut self) {
        self.restore_ready();
        while self.may_start() {
            let Some(task) = self.pick() else {
                break;
            };
            let slots = self.slots(task);
            // Checked, not saturating: a sum past `u32::MAX` does not fit, and must not
            // look equal to a `--jobs` of `u32::MAX`.
            match self.used.checked_add(slots) {
                Some(total) if total <= self.jobs => self.used = total,
                Some(_) | None => break,
            }
            if let Some(place) = self.places.get_mut(task) {
                *place = Place::Running;
            }
            let queued = self
                .queued
                .iter()
                .position(|q| q.task == task)
                .map(|index| self.queued.remove(index));
            let attempt = queued.as_ref().map_or(1, |q| q.attempt);
            self.attempt(task, attempt, slots, queued);
        }
    }

    /// The next task to start: the first ready (or due) one in the order of the tasks, unless
    /// an exclusive task is active (nothing starts beside it), or an exclusive task before it
    /// is waiting for everything to end (nothing passes it, as for a slot). The one exception
    /// is a task that needs a running service: it is what lets the service stop, and the
    /// exclusive task would wait for ever behind it.
    fn pick(&self) -> Option<usize> {
        let mut candidates: Vec<usize> = (0..self.tasks.len())
            .filter(|task| self.is_ready(*task) || self.is_due(*task))
            .collect();
        candidates.sort_by(|a, b| self.compare(*a, *b));
        let mut held_back = false;
        for task in candidates {
            if self.exclusive_active(task) {
                return None;
            }
            if self.is_exclusive(task) && !self.alone_for(task) {
                held_back = true;
                continue;
            }
            if held_back && !self.needs_running_service(task) {
                return None;
            }
            return Some(task);
        }
        None
    }

    fn needs_running_service(&self, task: usize) -> bool {
        self.tasks.get(task).is_some_and(|t| {
            t.needs
                .iter()
                .any(|need| self.running.iter().any(|r| r.service && r.task == *need))
        })
    }

    /// Asks the executor, once for each task and in their order, whether it restores the task
    /// that is ready (a hit of the cache). A restored task ends `ok` with no attempt, without a
    /// slot of `jobs` or of a class; its dependants may be ready at once, so it goes on until
    /// no task is restored.
    fn restore_ready(&mut self) {
        while self.may_start() {
            let next = (0..self.tasks.len())
                .filter(|task| self.is_ready(*task) && self.asked.get(*task) == Some(&false))
                .min_by(|a, b| self.compare(*a, *b));
            let Some(task) = next else {
                break;
            };
            if let Some(asked) = self.asked.get_mut(task) {
                *asked = true;
            }
            let before = self.executor.now().max(self.now);
            if !self.executor.restore(task) {
                continue;
            }
            self.now = self.now.max(self.executor.now());
            if let Some(first) = self.first_start.get_mut(task) {
                *first = Some(before);
            }
            if let Some(report) = self.reports.get_mut(task) {
                report.attempts = 0;
            }
            self.finish(task, State::Ok);
        }
    }

    /// Counts the wait of a task that waited for a slot of its class and is now admitted,
    /// refused or skipped.
    fn waited(&mut self, task: usize, queued: Option<Queued>) {
        let now = self.now;
        if let (Some(queued), Some(report)) = (queued, self.reports.get_mut(task)) {
            report.waited = report
                .waited
                .saturating_add(now.saturating_sub(queued.since));
            report.waiting_for = Some(queued.class);
        }
    }

    /// `task` waits for a slot of `class`: its slots of `jobs` are given back, it is asked
    /// again after [`SLOT_POLL`], and the executor is told when it starts waiting and every
    /// [`SAY_EVERY`].
    fn queue(
        &mut self,
        task: usize,
        attempt: u32,
        slots: u32,
        (class, holder): (String, String),
        before: Option<Queued>,
    ) {
        let now = self.now;
        self.used = self.used.saturating_sub(slots);
        if let Some(place) = self.places.get_mut(task) {
            *place = Place::Queued;
        }
        let (since, mut next_say) = before.map_or((now, now), |q| (q.since, q.next_say));
        if next_say <= now {
            self.executor
                .waiting(task, &class, &holder, now.saturating_sub(since));
            next_say = now.saturating_add(SAY_EVERY);
        }
        let position = self
            .queued
            .iter()
            .position(|q| q.task > task)
            .unwrap_or(self.queued.len());
        self.queued.insert(
            position,
            Queued {
                task,
                attempt,
                class,
                since,
                next_try: now.saturating_add(SLOT_POLL),
                next_say,
            },
        );
    }

    /// Once no new task may start (Ctrl-C, a failure without `--continue`), the tasks waiting
    /// for a slot of their class are skipped at once: they never started.
    fn stop_queued(&mut self) {
        if self.may_start() {
            return;
        }
        let skip = self.skip_reason();
        for queued in std::mem::take(&mut self.queued) {
            let task = queued.task;
            self.waited(task, Some(queued));
            self.finish(task, State::Skipped(skip));
        }
    }

    /// Why a task that never started was skipped, once nothing more starts.
    fn skip_reason(&self) -> Skip {
        match self.first_failure {
            Some(by) if self.interrupts == 0 => Skip::AfterFailure { by },
            Some(_) | None => Skip::AfterInterrupt,
        }
    }

    fn compare(&self, a: usize, b: usize) -> Ordering {
        self.rank.get(a).cmp(&self.rank.get(b))
    }

    /// Starts attempt `attempt` of `task`, which holds `slots`, once the executor admits it;
    /// `queued` when it waited for a slot of its class. An attempt that cannot be started has
    /// failed: its retry waits for [`backoff`], or the task has failed. An attempt the executor
    /// does not admit yet waits.
    fn attempt(&mut self, task: usize, attempt: u32, slots: u32, queued: Option<Queued>) {
        let refused = match self.executor.admit(task, attempt) {
            Admission::Granted => None,
            Admission::Refused(why) => Some(why),
            Admission::Waiting { class, holder } => {
                self.queue(task, attempt, slots, (class, holder), queued);
                return;
            }
        };
        self.waited(task, queued);
        let at = self.now;
        if let Some(first) = self.first_start.get_mut(task) {
            first.get_or_insert(at);
        }
        if let Some(report) = self.reports.get_mut(task) {
            report.attempts = attempt;
        }
        let started = match refused {
            Some(why) => Err(why),
            None => self.executor.start(task, attempt),
        };
        match started {
            Ok(handle) => {
                self.emit(Event::Started { task, attempt, at });
                let service = self.service_of(task);
                let timeout = match service {
                    Some((_, Readiness::Probe { timeout })) => Some(timeout),
                    Some((_, Readiness::AtStart)) => None,
                    None => self.tasks.get(task).and_then(|t| t.timeout),
                };
                let position = self
                    .running
                    .iter()
                    .position(|r| r.task > task)
                    .unwrap_or(self.running.len());
                self.running.insert(
                    position,
                    Running {
                        task,
                        handle,
                        attempt,
                        slots,
                        deadline: timeout.map(|t| at.saturating_add(t)),
                        stop: None,
                        kill_at: None,
                        killed: false,
                        service: service.is_some(),
                        ready: false,
                        failure: None,
                    },
                );
                if let Some((_, Readiness::AtStart)) = service {
                    self.set_ready(task);
                }
            }
            Err(why) => {
                let end = AttemptEnd::NotStarted(why);
                self.emit(Event::Ended {
                    task,
                    attempt,
                    end: end.clone(),
                    at,
                });
                if let Some(report) = self.reports.get_mut(task) {
                    report.failure = Some(end);
                }
                match self.retry(task, attempt) {
                    Some((next, of)) => {
                        let pending = Pending {
                            task,
                            attempt: next,
                            of,
                            slots,
                            at: at.saturating_add(backoff(next)),
                        };
                        let position = self
                            .pending
                            .iter()
                            .position(|p| p.task > task)
                            .unwrap_or(self.pending.len());
                        self.pending.insert(position, pending);
                    }
                    None => {
                        self.used = self.used.saturating_sub(slots);
                        self.fail(task, State::Failed);
                    }
                }
            }
        }
    }

    /// The next attempt of a task whose attempt `attempt` failed, and the number of attempts,
    /// when it has one left and the run still retries (no Ctrl-C, no `--fail-fast` stop).
    fn retry(&self, task: usize, attempt: u32) -> Option<(u32, u32)> {
        if self.service_of(task).is_some() {
            return None;
        }
        let retries = self.tasks.get(task).map_or(0, |t| t.retries);
        let of = retries.saturating_add(1);
        if attempt >= of || self.interrupts > 0 || self.fail_fast {
            return None;
        }
        Some((attempt.saturating_add(1), of))
    }

    /// Announces attempt `next` of `of` of `task`, which starts now: a retry is never silent,
    /// and never announced when it does not run.
    fn announce(&mut self, task: usize, next: u32, of: u32) {
        self.emit(Event::Retry {
            task,
            next,
            of,
            at: self.now,
        });
    }

    /// When the scheduler must look again without an attempt ending: a timeout, a kill, a
    /// retry due, a task waiting for a slot of its class to ask again, or at once for retries a
    /// Ctrl-C or `--fail-fast` cancels.
    fn next_deadline(&self) -> Option<Millis> {
        if !self.pending.is_empty() && (self.interrupts > 0 || self.fail_fast) {
            return Some(self.now);
        }
        self.running
            .iter()
            .filter_map(|r| {
                if r.stop.is_none() {
                    r.deadline
                } else if r.killed {
                    None
                } else {
                    r.kill_at
                }
            })
            .chain(self.pending.iter().map(|p| p.at))
            // A task due to ask again that waits for its slots of `jobs` is woken by an attempt
            // that ends, as a ready task is: its past time would be a busy loop.
            .chain(
                self.queued
                    .iter()
                    .map(|q| q.next_try)
                    .filter(|at| *at > self.now),
            )
            .min()
    }

    /// Starts the retries that are due, in the order of the plan; after a Ctrl-C or a
    /// `--fail-fast` stop, the task fails instead.
    fn start_pending(&mut self) {
        let cancelled = self.interrupts > 0 || self.fail_fast;
        let now = self.now;
        let (due, later): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|p| cancelled || p.at <= now);
        self.pending = later;
        for pending in due {
            if cancelled {
                self.used = self.used.saturating_sub(pending.slots);
                self.fail(pending.task, State::Failed);
            } else {
                self.announce(pending.task, pending.attempt, pending.of);
                self.attempt(pending.task, pending.attempt, pending.slots, None);
            }
        }
    }

    /// The first Ctrl-C asks every running task to stop and waits for them; the second kills
    /// them.
    fn interrupt(&mut self) {
        self.interrupts = self.interrupts.saturating_add(1);
        let count = self.interrupts;
        let at = self.now;
        self.emit(Event::Interrupt { count, at });
        let mut events = Vec::new();
        for running in &mut self.running {
            if count == 1 {
                running.stop = Some(Stop::Interrupt);
                self.executor
                    .terminate(&mut running.handle, Stop::Interrupt);
                events.push(Event::Terminate {
                    task: running.task,
                    why: Stop::Interrupt,
                    at,
                });
            } else if !running.killed {
                running.killed = true;
                self.executor.kill(&mut running.handle);
                events.push(Event::Kill {
                    task: running.task,
                    at,
                });
            }
        }
        for event in events {
            self.emit(event);
        }
    }

    fn timeouts_and_kills(&mut self) {
        let now = self.now;
        let grace = self.options.kill_grace;
        let mut events = Vec::new();
        for running in &mut self.running {
            if running.stop.is_none() && running.deadline.is_some_and(|d| d <= now) {
                running.stop = Some(Stop::Timeout);
                running.kill_at = Some(now.saturating_add(grace));
                self.executor.terminate(&mut running.handle, Stop::Timeout);
                events.push(Event::Terminate {
                    task: running.task,
                    why: Stop::Timeout,
                    at: now,
                });
            }
            if !running.killed && running.kill_at.is_some_and(|k| k <= now) {
                running.killed = true;
                self.executor.kill(&mut running.handle);
                events.push(Event::Kill {
                    task: running.task,
                    at: now,
                });
            }
        }
        for event in events {
            self.emit(event);
        }
    }

    /// Handles every attempt that ended, in the order of the plan. A retry started here is
    /// polled after the next wait.
    fn collect(&mut self) {
        let mut ended = Vec::new();
        let mut index = 0;
        while let Some(running) = self.running.get_mut(index) {
            match self.executor.poll(&mut running.handle) {
                Some(exit) => ended.push((self.running.remove(index), exit)),
                None => index += 1,
            }
        }
        for (running, exit) in ended {
            self.ended(running, exit);
        }
    }

    fn ended(&mut self, running: Running<E::Handle>, exit: Exit) {
        let task = running.task;
        let end = match (running.failure, running.stop, exit) {
            (Some(text), _, _) => AttemptEnd::Failed(text),
            (None, Some(Stop::Interrupt | Stop::FailFast | Stop::Done), _) => AttemptEnd::Stopped,
            (None, Some(Stop::Timeout), _) => AttemptEnd::TimedOut,
            // A service that ends by itself has failed, whatever its exit code.
            (None, None, Exit::Success) if running.service => {
                AttemptEnd::Failed("ended by itself".to_owned())
            }
            (None, None, Exit::Success) => AttemptEnd::Succeeded,
            (None, None, Exit::Failure(text)) => AttemptEnd::Failed(text),
        };
        self.emit(Event::Ended {
            task,
            attempt: running.attempt,
            end: end.clone(),
            at: self.now,
        });
        let state = match end {
            AttemptEnd::Succeeded if running.attempt > 1 => State::Flaky,
            AttemptEnd::Succeeded => State::Ok,
            AttemptEnd::Stopped if running.stop == Some(Stop::Done) => State::Stopped,
            AttemptEnd::Stopped => State::Interrupted,
            AttemptEnd::Failed(_) | AttemptEnd::TimedOut | AttemptEnd::NotStarted(_) => {
                let state = if end == AttemptEnd::TimedOut {
                    State::TimedOut
                } else {
                    State::Failed
                };
                if let Some(report) = self.reports.get_mut(task) {
                    report.failure = Some(end);
                }
                if let Some((next, of)) = self.retry(task, running.attempt) {
                    self.announce(task, next, of);
                    self.attempt(task, next, running.slots, None);
                    return;
                }
                self.used = self.used.saturating_sub(running.slots);
                self.fail(task, state);
                return;
            }
        };
        self.used = self.used.saturating_sub(running.slots);
        self.finish(task, state);
    }

    fn finish(&mut self, task: usize, state: State) {
        let at = self.now;
        let start = self.first_start.get(task).copied().flatten();
        if start.is_some()
            && let Some(end) = self.last_end.get_mut(task)
        {
            *end = Some(at);
        }
        if let Some(place) = self.places.get_mut(task) {
            *place = Place::Done;
        }
        if let Some(report) = self.reports.get_mut(task) {
            report.state = state;
            report.duration = start.map_or(0, |start| at.saturating_sub(start));
            if matches!(
                state,
                State::Ok | State::Stopped | State::Interrupted | State::Skipped(_)
            ) {
                report.failure = None;
            }
        }
        self.emit(Event::Finished { task, state, at });
        self.note_steps(task, state);
    }

    /// A task failed for good: its dependants are skipped, naming it, and the run does what
    /// the failure mode says.
    fn fail(&mut self, task: usize, state: State) {
        self.finish(task, state);
        self.first_failure.get_or_insert(task);
        let mut blocked = Vec::new();
        let mut stack: Vec<usize> = self.dependants.get(task).cloned().unwrap_or_default();
        while let Some(next) = stack.pop() {
            if self.places.get(next) == Some(&Place::Waiting) && !blocked.contains(&next) {
                blocked.push(next);
                stack.extend(self.dependants.get(next).into_iter().flatten());
            }
        }
        blocked.sort_unstable();
        for next in blocked {
            self.finish(next, State::Skipped(Skip::Blocked { by: task }));
        }
        if !self.steps.is_empty() {
            self.block_through_steps();
        }
        if self.options.on_failure == OnFailure::FailFast && !self.fail_fast {
            self.fail_fast = true;
            self.stop_all_for_fail_fast();
        } else if self.options.on_failure == OnFailure::Stop {
            // A service never ends by itself: nothing would finish the run.
            self.stop_services(Stop::FailFast);
        }
    }

    /// Every running service that is not being stopped is asked to stop, and killed after the
    /// grace.
    fn stop_services(&mut self, why: Stop) {
        let now = self.now;
        let kill_at = now.saturating_add(self.options.kill_grace);
        let mut events = Vec::new();
        for running in &mut self.running {
            if running.service && running.stop.is_none() {
                running.stop = Some(why);
                running.kill_at = Some(kill_at);
                self.executor.terminate(&mut running.handle, why);
                events.push(Event::Terminate {
                    task: running.task,
                    why,
                    at: now,
                });
            }
        }
        for event in events {
            self.emit(event);
        }
    }

    /// A service is ready: told once, and its readiness timeout no longer counts.
    fn set_ready(&mut self, task: usize) {
        let at = self.now;
        if let Some(running) = self.running.iter_mut().find(|r| r.task == task) {
            running.ready = true;
            running.deadline = None;
        }
        self.emit(Event::Ready { task, at });
    }

    /// Asks the executor whether each service that is not ready yet is.
    fn check_ready(&mut self) {
        let now = self.now;
        let kill_at = now.saturating_add(self.options.kill_grace);
        let mut ready = Vec::new();
        let mut events = Vec::new();
        for running in &mut self.running {
            if !running.service || running.ready || running.stop.is_some() {
                continue;
            }
            match self.executor.ready(&mut running.handle) {
                ReadyAnswer::Pending => {}
                ReadyAnswer::Ready => ready.push(running.task),
                ReadyAnswer::Failed(text) => {
                    running.failure = Some(text);
                    running.stop = Some(Stop::FailFast);
                    running.kill_at = Some(kill_at);
                    self.executor.terminate(&mut running.handle, Stop::FailFast);
                    events.push(Event::Terminate {
                        task: running.task,
                        why: Stop::FailFast,
                        at: now,
                    });
                }
            }
        }
        for task in ready {
            self.set_ready(task);
        }
        for event in events {
            self.emit(event);
        }
    }

    /// A service that is not held, and that every task that needs it has ended or been
    /// skipped (or that no task needs, once it is ready), is asked to stop.
    fn stop_idle_services(&mut self) {
        let now = self.now;
        let kill_at = now.saturating_add(self.options.kill_grace);
        let idle: Vec<usize> = self
            .running
            .iter()
            .filter(|r| r.service && r.stop.is_none())
            .filter(|r| self.service_of(r.task).is_some_and(|(held, _)| !held))
            .filter(|r| {
                let needed_by = self.dependants.get(r.task).map_or(&[][..], Vec::as_slice);
                (r.ready || !needed_by.is_empty())
                    && needed_by
                        .iter()
                        .all(|d| self.places.get(*d) == Some(&Place::Done))
            })
            .map(|r| r.task)
            .collect();
        let mut events = Vec::new();
        for running in &mut self.running {
            if idle.contains(&running.task) {
                running.stop = Some(Stop::Done);
                running.kill_at = Some(kill_at);
                self.executor.terminate(&mut running.handle, Stop::Done);
                events.push(Event::Terminate {
                    task: running.task,
                    why: Stop::Done,
                    at: now,
                });
            }
        }
        for event in events {
            self.emit(event);
        }
    }

    /// Only services run, and a task that needs one of them is ready but cannot start (the
    /// services hold every slot): it would wait for ever, so it has failed.
    fn fail_stuck(&mut self) {
        if !self.may_start()
            || !self.pending.is_empty()
            || !self.queued.is_empty()
            || self.running.iter().any(|r| !r.service)
        {
            return;
        }
        let stuck = (0..self.tasks.len()).find(|task| {
            self.is_ready(*task)
                && self.tasks.get(*task).is_some_and(|t| {
                    t.needs
                        .iter()
                        .any(|need| self.running.iter().any(|r| r.task == *need))
                })
        });
        let Some(task) = stuck else {
            return;
        };
        let at = self.now;
        let end = AttemptEnd::NotStarted("every slot is held by the services it needs".to_owned());
        self.emit(Event::Ended {
            task,
            attempt: 1,
            end: end.clone(),
            at,
        });
        if let Some(report) = self.reports.get_mut(task) {
            report.attempts = 1;
            report.failure = Some(end);
        }
        self.fail(task, State::Failed);
    }

    /// `--fail-fast`: every running task is asked to stop, and killed after the grace.
    fn stop_all_for_fail_fast(&mut self) {
        let now = self.now;
        let kill_at = now.saturating_add(self.options.kill_grace);
        let mut events = Vec::new();
        for running in &mut self.running {
            if matches!(running.stop, None | Some(Stop::Timeout)) {
                running.stop = Some(Stop::FailFast);
                running.kill_at = Some(running.kill_at.map_or(kill_at, |k| k.min(kill_at)));
                self.executor.terminate(&mut running.handle, Stop::FailFast);
                events.push(Event::Terminate {
                    task: running.task,
                    why: Stop::FailFast,
                    at: now,
                });
            }
        }
        for event in events {
            self.emit(event);
        }
    }

    /// The tasks that never started, once nothing runs.
    fn finish_waiting(&mut self) {
        let skip = self.skip_reason();
        for task in 0..self.tasks.len() {
            if self.places.get(task) == Some(&Place::Waiting) {
                self.finish(task, State::Skipped(skip));
            }
        }
    }
}

impl<E: Executor> Scheduler<'_, E> {
    /// Counts a task that ended for the steps it belongs to, then looks at every step again.
    fn note_steps(&mut self, task: usize, state: State) {
        if self.steps.is_empty() {
            return;
        }
        let passed = state.passed();
        let dead = matches!(
            state,
            State::Failed
                | State::TimedOut
                | State::Skipped(Skip::Blocked { .. } | Skip::BlockedByStep { .. })
        );
        let of = self.member_of.get(task).cloned().unwrap_or_default();
        for step in of {
            if passed && let Some(count) = self.remaining.get_mut(step) {
                *count = count.saturating_sub(1);
            }
            if dead && let Some(flag) = self.dead_task.get_mut(step) {
                *flag = true;
            }
        }
        self.refresh();
        self.announce_steps();
    }

    /// Tells the executor of each step that has just ended, in the order of the steps, with the
    /// report it will have in the outcome (MIS-0052). A step has ended when all of its tasks
    /// have and the steps it needs have announced (a gate, or a step none of whose tasks is
    /// affected, has no task), unless it was skipped when the plan was made, which ends it at
    /// once. What a step's report reads (its tasks' states, the final states of the steps it
    /// needs) does not change after that, so the event and the outcome agree.
    fn announce_steps(&mut self) {
        for index in 0..self.steps.len() {
            if self.announced.get(index) != Some(&false) {
                continue;
            }
            let Some(step) = self.steps.get(index) else {
                continue;
            };
            let ended = if step.skip.is_some() {
                true
            } else {
                // After the steps it needs, a step with tasks too: its line may name one of
                // them (a gate's culprit), and a step is said to end after what it waited for.
                step.needs
                    .iter()
                    .all(|need| self.announced.get(*need) == Some(&true))
                    && step
                        .tasks
                        .iter()
                        .all(|task| self.places.get(*task) == Some(&Place::Done))
            };
            if !ended {
                continue;
            }
            if let Some(flag) = self.announced.get_mut(index) {
                *flag = true;
            }
            if let Some(report) = self.report_for(index) {
                let at = self.now;
                self.emit(Event::StepFinished {
                    step: index,
                    report,
                    at,
                });
            }
        }
    }

    /// The report of one step, from the states of what it reads: its tasks, or the steps it
    /// needs, through the steps that have no task.
    fn report_for(&self, index: usize) -> Option<StepReport> {
        let mut wanted = std::collections::BTreeSet::new();
        let mut stack = vec![index];
        while let Some(at) = stack.pop() {
            if wanted.insert(at)
                && let Some(step) = self.steps.get(at)
                && step.tasks.is_empty()
                && step.skip.is_none()
            {
                stack.extend(step.needs.iter().copied());
            }
        }
        // Placeholders for the steps nothing reads.
        let mut states = vec![StepState::Success; self.steps.len()];
        let mut found = None;
        for at in wanted {
            let step = self.steps.get(at)?;
            let (state, flaky) = self.state_of(step, &states);
            if let Some(slot) = states.get_mut(at) {
                *slot = state;
            }
            found = Some(self.report_of(step, state, flaky));
        }
        found
    }

    fn state_of(&self, step: &Step, states: &[StepState]) -> (StepState, bool) {
        if step.tasks.is_empty() {
            (self.state_of_empty(step, states), false)
        } else {
            self.state_of_tasks(step)
        }
    }

    fn report_of(&self, step: &Step, state: StepState, flaky: bool) -> StepReport {
        StepReport {
            workflow: step.workflow.clone(),
            id: step.id.clone(),
            gate: step.gate,
            tasks: step.tasks.clone(),
            state,
            flaky,
            duration: self.duration_of(step),
        }
    }

    /// The status of every step, from the tasks that have ended and the statuses of the steps
    /// each needs (which come before it).
    fn refresh(&mut self) {
        for (index, step) in self.steps.iter().enumerate() {
            let status = if step.tasks.is_empty() {
                // A gate, or a step none of whose tasks is affected: it ends when the steps it
                // needs have.
                let mut status = Status::Open;
                for need in &step.needs {
                    match self.status.get(*need) {
                        Some(Status::Dead) => {
                            status = Status::Dead;
                            break;
                        }
                        Some(Status::Open) => {}
                        Some(Status::Pending) | None => status = Status::Pending,
                    }
                }
                status
            } else if self.dead_task.get(index) == Some(&true) {
                Status::Dead
            } else if self.remaining.get(index) == Some(&0) {
                Status::Open
            } else {
                Status::Pending
            };
            if let Some(slot) = self.status.get_mut(index) {
                *slot = status;
            }
        }
    }

    /// Why a task that waits can never start, from a step it waits for that is dead or a task
    /// it needs that is skipped for the same reason.
    fn blocked_by(&self, task: usize) -> Option<Skip> {
        if let Some(step) = self
            .barriers
            .get(task)
            .into_iter()
            .flatten()
            .find(|step| self.status.get(**step) == Some(&Status::Dead))
        {
            return Some(Skip::BlockedByStep { step: *step });
        }
        self.tasks.get(task)?.needs.iter().find_map(|need| {
            let report = self.reports.get(*need)?;
            if self.places.get(*need) != Some(&Place::Done) {
                return None;
            }
            match report.state {
                State::Failed | State::TimedOut => Some(Skip::Blocked { by: *need }),
                State::Skipped(skip @ (Skip::Blocked { .. } | Skip::BlockedByStep { .. })) => {
                    Some(skip)
                }
                State::Ok
                | State::Flaky
                | State::Stopped
                | State::Interrupted
                | State::Skipped(Skip::AfterFailure { .. } | Skip::AfterInterrupt) => None,
            }
        })
    }

    /// Skips the waiting tasks that wait for a step that can never be passed, and those that
    /// need such a task, until nothing changes.
    fn block_through_steps(&mut self) {
        loop {
            let mut changed = false;
            for task in 0..self.tasks.len() {
                if self.places.get(task) != Some(&Place::Waiting) {
                    continue;
                }
                if let Some(skip) = self.blocked_by(task) {
                    self.finish(task, State::Skipped(skip));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The final state of every step (DEC-0057 6), from the final states of the tasks and of
    /// the steps it needs.
    fn step_reports(&self) -> Vec<StepReport> {
        let mut states: Vec<StepState> = Vec::with_capacity(self.steps.len());
        let mut reports = Vec::with_capacity(self.steps.len());
        for step in self.steps {
            let (state, flaky) = self.state_of(step, &states);
            states.push(state);
            reports.push(self.report_of(step, state, flaky));
        }
        reports
    }

    /// A gate, or a step none of whose tasks is affected: from the steps it needs alone.
    fn state_of_empty(&self, step: &Step, states: &[StepState]) -> StepState {
        if let Some(skip) = step.skip {
            return StepState::Skipped(skip);
        }
        let needed = |index: &usize| states.get(*index).copied();
        let cancelled = step
            .needs
            .iter()
            .any(|need| needed(need) == Some(StepState::Cancelled));
        let unpassed = step
            .needs
            .iter()
            .find(|need| needed(need).is_some_and(|state| !state.passed()));
        match (step.gate, cancelled, unpassed) {
            (_, true, _) => StepState::Cancelled,
            (true, false, Some(_)) => StepState::Failure,
            (true, false, None) => StepState::Success,
            (false, false, Some(need)) => {
                StepState::Skipped(StepSkip::Blocked(Blocker::Step(*need)))
            }
            (false, false, None) => StepState::Skipped(StepSkip::NotAffected),
        }
    }

    /// A step with tasks: the first of cancelled, failure, timed out, skipped, success that
    /// applies to its tasks.
    fn state_of_tasks(&self, step: &Step) -> (StepState, bool) {
        let states: Vec<State> = step
            .tasks
            .iter()
            .filter_map(|task| self.reports.get(*task).map(|report| report.state))
            .collect();
        let any = |test: fn(&State) -> bool| states.iter().any(test);
        if any(|s| matches!(s, State::Interrupted | State::Skipped(Skip::AfterInterrupt))) {
            return (StepState::Cancelled, false);
        }
        if any(|s| matches!(s, State::Failed)) {
            return (StepState::Failure, false);
        }
        if any(|s| matches!(s, State::TimedOut)) {
            return (StepState::TimedOut, false);
        }
        if states.iter().any(|s| matches!(s, State::Skipped(_))) {
            // The first reason that names what blocked it: a step, then a task; else the stop
            // after a failure elsewhere.
            let by_step = states.iter().find_map(|s| match s {
                State::Skipped(Skip::BlockedByStep { step }) => Some(Blocker::Step(*step)),
                State::Ok
                | State::Flaky
                | State::Failed
                | State::TimedOut
                | State::Interrupted
                | State::Stopped
                | State::Skipped(_) => None,
            });
            let by_task = states.iter().find_map(|s| match s {
                State::Skipped(Skip::Blocked { by }) => Some(Blocker::Task(*by)),
                State::Ok
                | State::Flaky
                | State::Failed
                | State::TimedOut
                | State::Interrupted
                | State::Stopped
                | State::Skipped(_) => None,
            });
            let skip = by_step
                .or(by_task)
                .map_or(StepSkip::AfterFailure, StepSkip::Blocked);
            return (StepState::Skipped(skip), false);
        }
        (StepState::Success, any(|s| matches!(s, State::Flaky)))
    }

    /// From the first start of a task of the step to the last end.
    fn duration_of(&self, step: &Step) -> Option<Millis> {
        let first = step
            .tasks
            .iter()
            .filter_map(|task| self.first_start.get(*task).copied().flatten())
            .min()?;
        let last = step
            .tasks
            .iter()
            .filter_map(|task| self.last_end.get(*task).copied().flatten())
            .max()?;
        Some(last.saturating_sub(first))
    }
}
