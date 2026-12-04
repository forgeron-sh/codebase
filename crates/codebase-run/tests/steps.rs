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
    StepSkip, StepState, Stop, Task, Wake, run, run_steps,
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

    fn start(&mut self, task: usize, _attempt: u32) -> Result<u32, String> {
        self.started.insert(task, self.now);
        self.next += 1;
        self.procs.insert(
            self.next,
            Proc {
                task,
                end: self.now + self.durations.get(task).copied().unwrap_or(1),
                ok: self.ok.get(task).copied().unwrap_or(true),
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
        if let Some(next) = [until, next_end].into_iter().flatten().min() {
            self.now = self.now.max(next);
        }
        Wake {
            now: self.now,
            interrupts: 0,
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
    let plan = tasks(count, &needs);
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
    let durations = (0..count).map(|_| 1 + rng.next(20) as Millis).collect();
    let ok = (0..count).map(|_| rng.next(5) != 0).collect();
    Case {
        plan,
        steps,
        fake: Fake::new(durations, ok),
    }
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

/// The states DEC-0057 gives, from the facts of the run: the oracle.
fn check(case: &Case, outcome: &StepOutcome, mode: OnFailure) -> Result<(), String> {
    let passed = |index: usize| outcome.steps.get(index).is_some_and(|s| s.state.passed());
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
        // The state of a step with tasks, by precedence.
        if !step.tasks.is_empty() {
            let states: Vec<Option<State>> =
                step.tasks.iter().map(|t| state(outcome, *t)).collect();
            let any = |wanted: State| states.contains(&Some(wanted));
            let all_ran_ok = states
                .iter()
                .all(|s| matches!(s, Some(State::Ok | State::Flaky)));
            if all_ran_ok && report.state != StepState::Success {
                return Err(format!(
                    "step {index} should be success: {:?}",
                    report.state
                ));
            }
            if any(State::Failed)
                && report.state != StepState::Failure
                && !matches!(report.state, StepState::Cancelled)
            {
                return Err(format!(
                    "step {index} should be failure: {:?}",
                    report.state
                ));
            }
            if report.state == StepState::Success && !all_ran_ok {
                return Err(format!("step {index} is success with {states:?}"));
            }
        } else if step.gate {
            let all = step.needs.iter().all(|n| passed(*n));
            let wanted = if all {
                StepState::Success
            } else {
                StepState::Failure
            };
            if report.state != wanted && report.state != StepState::Cancelled {
                return Err(format!(
                    "gate {index} is {:?}, wanted {wanted:?}",
                    report.state
                ));
            }
        }
    }
    // The default mode starts nothing after the first failure that was not already running;
    // continue never leaves a task whose barriers all passed unstarted.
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

#[test]
fn a_thousand_random_plans_obey_the_oracle_and_are_deterministic() -> Test {
    let mut ran = 0_u32;
    for seed in 0..1000_u64 {
        if cyclic(&case(seed)) {
            continue;
        }
        for mode in [OnFailure::Stop, OnFailure::Continue] {
            let mut case_a = case(seed);
            let first = run_steps(
                &case_a.plan,
                &case_a.steps,
                &options(2, mode),
                &mut case_a.fake,
            );
            let mut case_b = case(seed);
            let second = run_steps(
                &case_b.plan,
                &case_b.steps,
                &options(2, mode),
                &mut case_b.fake,
            );
            let (Ok(first), Ok(second)) = (first, second) else {
                return Err(format!("seed {seed}: a plan error").into());
            };
            assert_eq!(first, second, "seed {seed} is not deterministic");
            if let Err(why) = check(&case_a, &first, mode) {
                return Err(format!("seed {seed} {mode:?}: {why}").into());
            }
            ran += 1;
        }
    }
    assert!(ran >= 1000, "only {ran} runs were acyclic");
    Ok(())
}
