//! Milestone J3 acceptance check (MIS-0050): the steps of a workflow are barriers.
//!
//! The scheduler runs against a fake executor with a fake clock, as in `schedule.rs`: a task
//! lasts a scripted time and ends with a scripted exit. The cases cover the barrier, the
//! blocked task that names the step, the gate, a step none of whose tasks is affected, the
//! failure modes, a task held by two steps, and a property test of 1000 seeds against an
//! oracle that is written from DEC-0057 alone.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_run::{
    Blocker, Event, Executor, Exit, Millis, OnFailure, Options, Skip, State, Step, StepOutcome,
    StepReport, StepSkip, StepState, Stop, Task, Wake, run, run_steps,
};

type Test = Result<(), Box<dyn Error>>;

struct Proc {
    task: usize,
    end: Millis,
    ok: bool,
}

/// A fake executor: task `i` lasts `durations[i]` and ends `ok[i]`.
struct Fake {
    now: Millis,
    durations: Vec<Millis>,
    ok: Vec<bool>,
    procs: BTreeMap<u32, Proc>,
    next: u32,
    /// For each task: when it started and when it ended.
    started: BTreeMap<usize, Millis>,
    ended: BTreeMap<usize, Millis>,
    /// For each task, how many leading attempts fail (the others follow `ok`).
    fail_attempts: BTreeMap<usize, u32>,
    /// When Ctrl-C is delivered.
    interrupts: Vec<Millis>,
    delivered: usize,
    /// Every attempt as (start, end), for the bound of the slots.
    intervals: Vec<(Millis, Millis)>,
    open: BTreeMap<u32, Millis>,
}

impl Fake {
    fn new(durations: Vec<Millis>, ok: Vec<bool>) -> Self {
        Self {
            now: 0,
            durations,
            ok,
            procs: BTreeMap::new(),
            next: 0,
            started: BTreeMap::new(),
            ended: BTreeMap::new(),
            fail_attempts: BTreeMap::new(),
            interrupts: Vec::new(),
            delivered: 0,
            intervals: Vec::new(),
            open: BTreeMap::new(),
        }
    }

    fn all(count: usize, duration: Millis) -> Self {
        Self::new(vec![duration; count], vec![true; count])
    }

    fn failing(count: usize, failing: &[usize]) -> Self {
        let ok = (0..count).map(|i| !failing.contains(&i)).collect();
        Self::new(vec![10; count], ok)
    }
}

impl Executor for Fake {
    type Handle = u32;

    fn now(&mut self) -> Millis {
        self.now
    }

    fn start(&mut self, task: usize, attempt: u32) -> Result<u32, String> {
        self.started.insert(task, self.now);
        self.next += 1;
        self.open.insert(self.next, self.now);
        let failing = self.fail_attempts.get(&task).copied().unwrap_or(0);
        self.procs.insert(
            self.next,
            Proc {
                task,
                end: self.now + self.durations.get(task).copied().unwrap_or(1),
                ok: attempt > failing && self.ok.get(task).copied().unwrap_or(true),
            },
        );
        Ok(self.next)
    }

    fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
        if self.procs.get(handle).is_none_or(|p| p.end > self.now) {
            return None;
        }
        let proc = self.procs.remove(handle)?;
        self.ended.insert(proc.task, proc.end);
        if let Some(start) = self.open.remove(handle) {
            self.intervals.push((start, proc.end));
        }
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
        self.terminate(handle, Stop::Timeout);
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        let next_end = self.procs.values().map(|p| p.end).min();
        let next_interrupt = self.interrupts.get(self.delivered).copied();
        if let Some(next) = [until, next_end, next_interrupt]
            .into_iter()
            .flatten()
            .min()
        {
            self.now = self.now.max(next);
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

    fn event(&mut self, _event: &Event) {}
}

fn tasks(count: usize, needs: &[(usize, usize)]) -> Vec<Task> {
    (0..count)
        .map(|i| Task {
            project: "p".to_owned(),
            name: format!("t{i:03}"),
            needs: needs
                .iter()
                .filter(|(task, _)| *task == i)
                .map(|(_, need)| *need)
                .collect(),
            cpus: 1,
            retries: 0,
            timeout: None,
            ..Task::default()
        })
        .collect()
}

fn step(id: &str, held: &[usize], needs: &[usize]) -> Step {
    Step {
        workflow: "ci".to_owned(),
        id: id.to_owned(),
        gate: false,
        tasks: held.to_vec(),
        needs: needs.to_vec(),
        skip: None,
    }
}

fn gate(id: &str, needs: &[usize]) -> Step {
    Step {
        gate: true,
        ..step(id, &[], needs)
    }
}

fn options(jobs: u32, on_failure: OnFailure) -> Options {
    Options {
        jobs,
        on_failure,
        kill_grace: 50,
        record_events: true,
    }
}

fn state(outcome: &StepOutcome, task: usize) -> Option<State> {
    outcome.outcome.reports.get(task).map(|r| r.state)
}

fn step_state(outcome: &StepOutcome, index: usize) -> Option<StepState> {
    outcome.steps.get(index).map(|s| s.state)
}

#[test]
fn no_task_of_a_step_starts_before_the_steps_it_needs_have_ended() -> Test {
    // fmt holds 0 and 1, build holds 2 and 3 and needs fmt; four slots, so only the barrier
    // keeps 2 and 3 from starting at once.
    let plan = tasks(4, &[]);
    let steps = [step("fmt", &[0, 1], &[]), step("build", &[2, 3], &[0])];
    let mut fake = Fake::new(vec![30, 10, 5, 5], vec![true; 4]);
    let outcome = run_steps(&plan, &steps, &options(4, OnFailure::Stop), &mut fake)?;
    assert_eq!(fake.started.get(&0), Some(&0));
    assert_eq!(fake.started.get(&1), Some(&0));
    assert_eq!(fake.started.get(&2), Some(&30));
    assert_eq!(fake.started.get(&3), Some(&30));
    assert_eq!(step_state(&outcome, 0), Some(StepState::Success));
    assert_eq!(step_state(&outcome, 1), Some(StepState::Success));
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_run_without_steps_is_the_run_of_the_tasks() -> Test {
    let plan = tasks(5, &[(2, 0), (3, 1), (4, 3)]);
    let mut left = Fake::new(vec![7, 3, 5, 2, 9], vec![true, false, true, true, true]);
    let mut right = Fake::new(vec![7, 3, 5, 2, 9], vec![true, false, true, true, true]);
    let plain = run(&plan, &options(2, OnFailure::Continue), &mut left)?;
    let stepped = run_steps(&plan, &[], &options(2, OnFailure::Continue), &mut right)?;
    assert_eq!(plain, stepped.outcome);
    assert!(stepped.steps.is_empty());
    Ok(())
}

#[test]
fn a_task_behind_a_failed_step_is_blocked_and_names_the_step() -> Test {
    let plan = tasks(3, &[]);
    let steps = [step("fmt", &[0], &[]), step("build", &[1], &[0])];
    let mut fake = Fake::failing(3, &[0]);
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::Continue), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::BlockedByStep { step: 0 }))
    );
    assert_eq!(step_state(&outcome, 0), Some(StepState::Failure));
    assert_eq!(
        step_state(&outcome, 1),
        Some(StepState::Skipped(StepSkip::Blocked(Blocker::Step(0))))
    );
    assert!(!fake.started.contains_key(&1));
    assert_eq!(outcome.outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_gate_passes_when_the_steps_it_needs_do_and_fails_when_one_does_not() -> Test {
    // gate "ready" needs a (0) and b (1); deploy (2) needs the gate.
    let plan = tasks(3, &[]);
    let steps = [
        step("a", &[0], &[]),
        step("b", &[1], &[]),
        gate("ready", &[0, 1]),
        step("deploy", &[2], &[2]),
    ];
    let mut good = Fake::all(3, 10);
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::Stop), &mut good)?;
    assert_eq!(step_state(&outcome, 2), Some(StepState::Success));
    assert_eq!(good.started.get(&2), Some(&10));
    assert_eq!(outcome.steps.get(2).and_then(|s| s.duration), None);

    let mut bad = Fake::failing(3, &[1]);
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::Continue), &mut bad)?;
    assert_eq!(step_state(&outcome, 2), Some(StepState::Failure));
    assert_eq!(
        state(&outcome, 2),
        Some(State::Skipped(Skip::BlockedByStep { step: 2 }))
    );
    assert!(!bad.started.contains_key(&2));
    Ok(())
}

#[test]
fn a_step_with_no_affected_task_counts_as_passed() -> Test {
    // "lint" holds nothing and is no gate (--affected): it is skipped, not affected, and the
    // step that needs it still runs.
    let plan = tasks(1, &[]);
    let steps = [step("lint", &[], &[]), step("build", &[0], &[0])];
    let mut fake = Fake::all(1, 10);
    let outcome = run_steps(&plan, &steps, &options(1, OnFailure::Stop), &mut fake)?;
    assert_eq!(
        step_state(&outcome, 0),
        Some(StepState::Skipped(StepSkip::NotAffected))
    );
    assert_eq!(step_state(&outcome, 1), Some(StepState::Success));
    assert_eq!(state(&outcome, 0), Some(State::Ok));
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_step_skipped_when_the_plan_was_made_counts_as_passed() -> Test {
    // Instances skipped for their `when` or their platform (MIS-0051): reported with their
    // reason, never waiting, and the step that needs them runs.
    let plan = tasks(1, &[]);
    let when = Step {
        skip: Some(StepSkip::When),
        ..step("lint (a)", &[], &[])
    };
    let platform = Step {
        skip: Some(StepSkip::Platform),
        ..step("lint (b)", &[], &[])
    };
    let steps = [when, platform, step("build", &[0], &[0, 1])];
    let mut fake = Fake::all(1, 10);
    let outcome = run_steps(&plan, &steps, &options(1, OnFailure::Stop), &mut fake)?;
    assert_eq!(
        step_state(&outcome, 0),
        Some(StepState::Skipped(StepSkip::When))
    );
    assert_eq!(
        step_state(&outcome, 1),
        Some(StepState::Skipped(StepSkip::Platform))
    );
    assert_eq!(step_state(&outcome, 2), Some(StepState::Success));
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn after_a_failure_the_default_starts_nothing_behind_the_barrier() -> Test {
    let plan = tasks(3, &[]);
    let steps = [step("fmt", &[0], &[]), step("build", &[1, 2], &[0])];
    let mut fake = Fake::failing(3, &[0]);
    let outcome = run_steps(&plan, &steps, &options(1, OnFailure::Stop), &mut fake)?;
    assert!(fake.started.len() == 1);
    assert_eq!(step_state(&outcome, 0), Some(StepState::Failure));
    assert!(matches!(
        step_state(&outcome, 1),
        Some(StepState::Skipped(_))
    ));
    assert_eq!(outcome.outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_task_in_two_steps_waits_for_the_needs_of_both() -> Test {
    // Task 2 is held by "late" (needs a) and by "other" (needs b): it starts after both.
    let plan = tasks(3, &[]);
    let steps = [
        step("a", &[0], &[]),
        step("b", &[1], &[]),
        step("late", &[2], &[0]),
        step("other", &[2], &[1]),
    ];
    let mut fake = Fake::new(vec![10, 40, 5], vec![true; 3]);
    let outcome = run_steps(&plan, &steps, &options(3, OnFailure::Stop), &mut fake)?;
    assert_eq!(fake.started.get(&2), Some(&40));
    assert_eq!(step_state(&outcome, 2), Some(StepState::Success));
    assert_eq!(step_state(&outcome, 3), Some(StepState::Success));
    Ok(())
}

#[test]
fn a_step_that_needs_a_later_step_or_holds_a_missing_task_is_a_plan_error() {
    let plan = tasks(1, &[]);
    let mut fake = Fake::all(1, 1);
    let later = [step("a", &[0], &[1]), step("b", &[], &[])];
    let err = run_steps(&plan, &later, &options(1, OnFailure::Stop), &mut fake);
    assert!(err.is_err());
    let missing = [step("a", &[4], &[])];
    let err = run_steps(&plan, &missing, &options(1, OnFailure::Stop), &mut fake);
    assert!(err.is_err());
}

#[test]
fn ctrl_c_cancels_the_steps_and_the_gate_and_starts_nothing_behind_them() -> Test {
    // a (0, long) -> gate -> after (1): Ctrl-C at 50 while task 0 runs.
    let plan = tasks(2, &[]);
    let steps = [
        step("a", &[0], &[]),
        gate("ready", &[0]),
        step("after", &[1], &[1]),
    ];
    let mut fake = Fake::new(vec![200, 10], vec![true; 2]);
    fake.interrupts = vec![50];
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::Continue), &mut fake)?;
    assert!(outcome.outcome.interrupted);
    assert_eq!(outcome.outcome.exit_code(), 130);
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    assert_eq!(step_state(&outcome, 0), Some(StepState::Cancelled));
    assert_eq!(step_state(&outcome, 1), Some(StepState::Cancelled));
    assert_eq!(step_state(&outcome, 2), Some(StepState::Cancelled));
    assert!(!fake.started.contains_key(&1));
    Ok(())
}

#[test]
fn fail_fast_ends_the_running_tasks_and_cancels_their_step() -> Test {
    // Task 0 fails at 10 while task 1 runs until 500: fail-fast stops task 1.
    let plan = tasks(3, &[]);
    let steps = [
        step("a", &[0], &[]),
        step("b", &[1], &[]),
        gate("ready", &[0, 1]),
        step("after", &[2], &[2]),
    ];
    let mut fake = Fake::new(vec![10, 500, 10], vec![false, true, true]);
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::FailFast), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(state(&outcome, 1), Some(State::Interrupted));
    assert!(fake.ended.get(&1).is_some_and(|end| *end < 500));
    assert_eq!(step_state(&outcome, 0), Some(StepState::Failure));
    assert_eq!(step_state(&outcome, 1), Some(StepState::Cancelled));
    assert_eq!(step_state(&outcome, 2), Some(StepState::Cancelled));
    assert!(!fake.started.contains_key(&2));
    assert_eq!(outcome.outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_retry_that_passes_keeps_the_step_a_success_and_marks_it_flaky() -> Test {
    let mut plan = tasks(2, &[]);
    for task in &mut plan {
        task.retries = 1;
    }
    let steps = [step("a", &[0], &[]), step("b", &[1], &[0])];
    let mut fake = Fake::all(2, 10);
    fake.fail_attempts.insert(0, 1);
    let outcome = run_steps(&plan, &steps, &options(1, OnFailure::Stop), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Flaky));
    assert_eq!(step_state(&outcome, 0), Some(StepState::Success));
    assert_eq!(outcome.steps.first().map(|s| s.flaky), Some(true));
    // The second step waited for the retry, not for the first attempt.
    assert_eq!(fake.started.get(&1), Some(&20));
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_timeout_makes_its_step_timed_out_and_blocks_what_waits_for_it() -> Test {
    let mut plan = tasks(2, &[]);
    if let Some(task) = plan.first_mut() {
        task.timeout = Some(30);
    }
    let steps = [
        step("a", &[0], &[]),
        gate("ready", &[0]),
        step("b", &[1], &[1]),
    ];
    let mut fake = Fake::new(vec![500, 10], vec![true; 2]);
    let outcome = run_steps(&plan, &steps, &options(2, OnFailure::Continue), &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::TimedOut));
    assert_eq!(step_state(&outcome, 0), Some(StepState::TimedOut));
    assert_eq!(step_state(&outcome, 1), Some(StepState::Failure));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::BlockedByStep { step: 1 }))
    );
    assert_eq!(
        step_state(&outcome, 2),
        Some(StepState::Skipped(StepSkip::Blocked(Blocker::Step(1))))
    );
    assert_eq!(outcome.outcome.exit_code(), 1);
    Ok(())
}

/// A small deterministic generator (no dependency).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let bound = u64::try_from(below.max(1)).unwrap_or(1);
        usize::try_from((self.0 >> 33) % bound).unwrap_or(0)
    }
}

struct Case {
    plan: Vec<Task>,
    steps: Vec<Step>,
    fake: Fake,
}

fn case(seed: u64) -> Case {
    let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32);
    let count = 1 + rng.next(8);
    let mut needs = Vec::new();
    for task in 1..count {
        if rng.next(4) == 0 {
            needs.push((task, rng.next(task)));
        }
    }
    let mut plan = tasks(count, &needs);
    let step_count = 1 + rng.next(5);
    let mut steps = Vec::new();
    for index in 0..step_count {
        let held: Vec<usize> = (0..count).filter(|_| rng.next(3) == 0).collect();
        let mut waits: Vec<usize> = (0..index).filter(|_| rng.next(3) == 0).collect();
        waits.dedup();
        let id = format!("s{index}");
        // A held task may only be needed by a task of a later step, never of an earlier one:
        // the generator does not avoid cycles, the scheduler must not hang on one, and a
        // plan with a cycle has its tasks skipped or unreached, which the oracle accepts.
        steps.push(if held.is_empty() && rng.next(2) == 0 {
            gate(&id, &waits)
        } else {
            step(&id, &held, &waits)
        });
    }
    let mut durations: Vec<Millis> = (0..count).map(|_| 1 + rng.next(20) as Millis).collect();
    let ok: Vec<bool> = (0..count).map(|_| rng.next(5) != 0).collect();
    let mut fail_attempts = BTreeMap::new();
    for (index, task) in plan.iter_mut().enumerate() {
        task.retries = u32::try_from(rng.next(3)).unwrap_or(0);
        if rng.next(4) == 0 {
            fail_attempts.insert(index, 1 + u32::try_from(rng.next(3)).unwrap_or(0));
        }
        // A task that times out always does: it lasts well past its timeout.
        if rng.next(6) == 0 {
            task.timeout = Some(30);
            if let Some(duration) = durations.get_mut(index) {
                *duration = 100;
            }
        }
    }
    let mut fake = Fake::new(durations, ok);
    fake.fail_attempts = fail_attempts;
    if rng.next(4) == 0 {
        let first = 1 + rng.next(60) as Millis;
        fake.interrupts.push(first);
        if rng.next(3) == 0 {
            fake.interrupts.push(first + 1 + rng.next(30) as Millis);
        }
    }
    Case { plan, steps, fake }
}

/// Whether tasks and steps wait for each other in a circle: such a plan is a plan error before
/// it reaches the scheduler, so the cases that are one are left out.
fn cyclic(case: &Case) -> bool {
    let tasks = case.plan.len();
    let total = tasks + case.steps.len();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (index, task) in case.plan.iter().enumerate() {
        edges.extend(task.needs.iter().map(|need| (*need, index)));
    }
    for (index, step) in case.steps.iter().enumerate() {
        let node = tasks + index;
        edges.extend(step.tasks.iter().map(|task| (*task, node)));
        for need in &step.needs {
            let needed = tasks + *need;
            edges.push((needed, node));
            edges.extend(step.tasks.iter().map(|task| (needed, *task)));
        }
    }
    let mut degree = vec![0_usize; total];
    for (_, to) in &edges {
        if let Some(slot) = degree.get_mut(*to) {
            *slot += 1;
        }
    }
    let mut ready: Vec<usize> = (0..total).filter(|n| degree.get(*n) == Some(&0)).collect();
    let mut seen = 0;
    while let Some(node) = ready.pop() {
        seen += 1;
        for (_, to) in edges.iter().filter(|(from, _)| *from == node) {
            if let Some(slot) = degree.get_mut(*to) {
                *slot -= 1;
                if *slot == 0 {
                    ready.push(*to);
                }
            }
        }
    }
    seen != total
}

/// What the task at `index` must end as when nothing cancelled the run and it started: from the
/// inputs alone (its script, its retries, its timeout).
fn expected_task(case: &Case, index: usize) -> State {
    let retries = case.plan.get(index).map_or(0, |t| t.retries);
    if case.plan.get(index).is_some_and(|t| t.timeout.is_some()) {
        return State::TimedOut;
    }
    let fails = case.fake.ok.get(index) == Some(&false);
    let first_ok = case.fake.fail_attempts.get(&index).copied().unwrap_or(0);
    if fails || first_ok > retries {
        State::Failed
    } else if first_ok > 0 {
        State::Flaky
    } else {
        State::Ok
    }
}

/// The state of a step with tasks, from the states of its tasks (DEC-0057 6): the first of
/// cancelled, failure, timed out, skipped, success.
fn expected_step(states: &[State]) -> (StepState, bool) {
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
    if any(|s| matches!(s, State::Skipped(_))) {
        let blocker = states
            .iter()
            .find_map(|s| match s {
                State::Skipped(Skip::BlockedByStep { step }) => Some(Blocker::Step(*step)),
                State::Ok
                | State::Flaky
                | State::Failed
                | State::TimedOut
                | State::Interrupted
                | State::Stopped
                | State::Skipped(_) => None,
            })
            .or_else(|| {
                states.iter().find_map(|s| match s {
                    State::Skipped(Skip::Blocked { by }) => Some(Blocker::Task(*by)),
                    State::Ok
                    | State::Flaky
                    | State::Failed
                    | State::TimedOut
                    | State::Interrupted
                    | State::Stopped
                    | State::Skipped(_) => None,
                })
            });
        return (
            StepState::Skipped(blocker.map_or(StepSkip::AfterFailure, StepSkip::Blocked)),
            false,
        );
    }
    (StepState::Success, any(|s| matches!(s, State::Flaky)))
}

/// The states DEC-0057 gives, from the facts of the run: the oracle.
fn check(case: &Case, outcome: &StepOutcome, mode: OnFailure, jobs: u32) -> Result<(), String> {
    let passed = |index: usize| outcome.steps.get(index).is_some_and(|s| s.state.passed());
    let interrupted = case.fake.delivered > 0;
    let cancelled_run = interrupted || mode == OnFailure::FailFast;
    if interrupted != outcome.outcome.interrupted {
        return Err("the run's `interrupted` is not the delivery of a Ctrl-C".to_owned());
    }
    if interrupted && outcome.outcome.exit_code() != 130 {
        return Err(format!("exit {} after Ctrl-C", outcome.outcome.exit_code()));
    }
    // No task starts after the first Ctrl-C; the slot bound holds at every start.
    let first = case.fake.interrupts.first().filter(|_| interrupted);
    if let Some((task, at, first)) = first.and_then(|first| {
        let late = case.fake.started.iter().find(|(_, at)| *at > first)?;
        Some((late.0, late.1, first))
    }) {
        return Err(format!(
            "task {task} started at {at} after Ctrl-C at {first}"
        ));
    }
    for (start, _) in &case.fake.intervals {
        let running = case
            .fake
            .intervals
            .iter()
            .filter(|(s, e)| s <= start && start < e)
            .count();
        if running > usize::try_from(jobs).unwrap_or(usize::MAX) {
            return Err(format!(
                "{running} attempts run at {start} with {jobs} jobs"
            ));
        }
    }
    // Each task: skipped when it never started; the state its script gives when nothing
    // cancelled the run; a skip names a blocker that really did not pass.
    for (task, report) in outcome.outcome.reports.iter().enumerate() {
        let started = case.fake.started.contains_key(&task);
        match report.state {
            State::Skipped(Skip::Blocked { by }) => {
                let blocker = outcome.outcome.reports.get(by).map(|r| r.state);
                if matches!(blocker, Some(State::Ok | State::Flaky | State::Stopped)) {
                    return Err(format!("task {task} blocked by task {by}, which passed"));
                }
            }
            State::Skipped(Skip::BlockedByStep { step }) => {
                if passed(step) {
                    return Err(format!("task {task} blocked by step {step}, which passed"));
                }
            }
            State::Skipped(_) => {}
            state if !cancelled_run => {
                if !started {
                    return Err(format!("task {task} is {state:?} and never started"));
                }
                let wanted = expected_task(case, task);
                if state != wanted {
                    return Err(format!("task {task} is {state:?}, wanted {wanted:?}"));
                }
            }
            State::Ok
            | State::Flaky
            | State::Failed
            | State::TimedOut
            | State::Interrupted
            | State::Stopped => {}
        }
        if started && matches!(report.state, State::Skipped(_)) {
            return Err(format!("task {task} started and is skipped"));
        }
    }
    for (index, step) in case.steps.iter().enumerate() {
        let report = outcome
            .steps
            .get(index)
            .ok_or_else(|| format!("no report for step {index}"))?;
        // Barrier: a task of the step that started did so after every needed step ended, and
        // every needed step passed.
        for task in &step.tasks {
            if let Some(start) = case.fake.started.get(task) {
                for need in &step.needs {
                    if !passed(*need) {
                        return Err(format!("task {task} started behind step {need}"));
                    }
                    let needed = case.steps.get(*need).ok_or("no needed step")?;
                    let end = needed
                        .tasks
                        .iter()
                        .filter_map(|t| case.fake.ended.get(t))
                        .max()
                        .copied()
                        .unwrap_or(0);
                    if *start < end {
                        return Err(format!("task {task} started at {start} before {end}"));
                    }
                }
            }
        }
        let (wanted, flaky) = if step.tasks.is_empty() {
            let states: Vec<StepState> = step
                .needs
                .iter()
                .filter_map(|n| outcome.steps.get(*n).map(|s| s.state))
                .collect();
            let first_unpassed = step.needs.iter().find(|n| !passed(**n)).copied();
            let wanted = if states.contains(&StepState::Cancelled) {
                StepState::Cancelled
            } else {
                match (step.gate, first_unpassed) {
                    (true, None) => StepState::Success,
                    (true, Some(_)) => StepState::Failure,
                    (false, None) => StepState::Skipped(StepSkip::NotAffected),
                    (false, Some(need)) => {
                        StepState::Skipped(StepSkip::Blocked(Blocker::Step(need)))
                    }
                }
            };
            (wanted, false)
        } else {
            let states: Vec<State> = step
                .tasks
                .iter()
                .filter_map(|t| state(outcome, *t))
                .collect();
            expected_step(&states)
        };
        if report.state != wanted || report.flaky != flaky {
            return Err(format!(
                "step {index} is {:?} (flaky {}), wanted {wanted:?} (flaky {flaky})",
                report.state, report.flaky
            ));
        }
    }
    // Continue never leaves a task whose barriers all passed unstarted for a failure.
    if mode == OnFailure::Continue {
        for (task, report) in outcome.outcome.reports.iter().enumerate() {
            if matches!(report.state, State::Skipped(Skip::AfterFailure { .. })) {
                return Err(format!(
                    "task {task} skipped after a failure with --continue"
                ));
            }
        }
    }
    Ok(())
}

/// MIS-0052: each step ends once, with the report the outcome holds, after its tasks.
fn check_events(steps: &[Step], outcome: &StepOutcome) -> Result<(), String> {
    let events = &outcome.outcome.events;
    for (index, step) in steps.iter().enumerate() {
        let ended: Vec<(usize, &StepReport)> = events
            .iter()
            .enumerate()
            .filter_map(|(at, event)| match event {
                Event::StepFinished { step, report, .. } if *step == index => Some((at, report)),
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
            .collect();
        let [(at, report)] = ended.as_slice() else {
            return Err(format!("step {index} ended {} times", ended.len()));
        };
        if outcome.steps.get(index) != Some(*report) {
            return Err(format!(
                "step {index}: the event says {report:?}, the outcome {:?}",
                outcome.steps.get(index)
            ));
        }
        for task in &step.tasks {
            let finished = events
                .iter()
                .position(|event| matches!(event, Event::Finished { task: t, .. } if t == task));
            if finished.is_none_or(|finished| finished > *at) {
                return Err(format!("step {index} ended before its task {task} did"));
            }
        }
        for need in &step.needs {
            let needed = events.iter().position(
                |event| matches!(event, Event::StepFinished { step, .. } if step == need),
            );
            if step.skip.is_none() && needed.is_none_or(|needed| needed > *at) {
                return Err(format!(
                    "step {index} ended before the step {need} it needs"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn every_step_ends_once_with_its_final_report_after_its_tasks() -> Test {
    // fmt (0, 1) -> build (2) -> the gate; a step skipped when the plan was made ends first.
    let plan = tasks(3, &[]);
    let mut skipped = step("docs", &[], &[]);
    skipped.skip = Some(StepSkip::When);
    let steps = [
        skipped,
        step("fmt", &[0, 1], &[]),
        step("build", &[2], &[1]),
        gate("ready", &[1, 2]),
    ];
    let mut fake = Fake::new(vec![30, 10, 5], vec![true; 3]);
    let outcome = run_steps(&plan, &steps, &options(4, OnFailure::Stop), &mut fake)?;
    check_events(&steps, &outcome)?;
    let first_start = outcome
        .outcome
        .events
        .iter()
        .position(|event| matches!(event, Event::Started { .. }))
        .ok_or("no start")?;
    let docs = outcome
        .outcome
        .events
        .iter()
        .position(|event| matches!(event, Event::StepFinished { step: 0, .. }))
        .ok_or("no end of docs")?;
    assert!(
        docs < first_start,
        "a skipped step ends before any task starts"
    );
    // A run with no step has no such event.
    let mut plain = Fake::new(vec![1, 1, 1], vec![true; 3]);
    let outcome = run_steps(&plan, &[], &options(2, OnFailure::Stop), &mut plain)?;
    assert!(
        !outcome
            .outcome
            .events
            .iter()
            .any(|event| matches!(event, Event::StepFinished { .. }))
    );
    Ok(())
}

#[test]
fn a_thousand_random_plans_obey_the_oracle_and_are_deterministic() -> Test {
    let mut ran = 0_u32;
    for seed in 0..1000_u64 {
        if cyclic(&case(seed)) {
            continue;
        }
        for mode in [OnFailure::Stop, OnFailure::Continue, OnFailure::FailFast] {
            let jobs = 1 + u32::try_from(seed % 3).unwrap_or(0);
            let mut case_a = case(seed);
            let first = run_steps(
                &case_a.plan,
                &case_a.steps,
                &options(jobs, mode),
                &mut case_a.fake,
            );
            let mut case_b = case(seed);
            let second = run_steps(
                &case_b.plan,
                &case_b.steps,
                &options(jobs, mode),
                &mut case_b.fake,
            );
            let (Ok(first), Ok(second)) = (first, second) else {
                return Err(format!("seed {seed}: a plan error").into());
            };
            assert_eq!(first, second, "seed {seed} is not deterministic");
            if let Err(why) = check(&case_a, &first, mode, jobs) {
                return Err(format!("seed {seed} {mode:?} jobs {jobs}: {why}").into());
            }
            if let Err(why) = check_events(&case_a.steps, &first) {
                return Err(format!("seed {seed} {mode:?} jobs {jobs}: {why}").into());
            }
            ran += 1;
        }
    }
    assert!(ran >= 1000, "only {ran} runs were acyclic");
    Ok(())
}
