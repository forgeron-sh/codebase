//! Milestones S1 to S3 acceptance checks (MIS-0121): the scheduler runs persistent tasks.
//!
//! Every case runs the scheduler against the fake executor of `common`: a service says when it
//! is ready, runs until it is stopped, and may exit by itself. The sequence of events is exact.

mod common;

use std::error::Error;

use codebase_run::{
    AttemptEnd, Event, OnFailure, Readiness, Skip, State, Step, StepState, run_steps,
};

use common::{
    Fake, exits_after, fail, go, names, never_ready, not_ready_because, pass, ready_after, service,
    serving, start_time, state, stubborn, task,
};

type Test = Result<(), Box<dyn Error>>;

const AT_START: Readiness = Readiness::AtStart;

fn probe(timeout: u64) -> Readiness {
    Readiness::Probe { timeout }
}

// S1: readiness.

#[test]
fn a_service_ready_at_start_lets_its_dependant_start_at_once() -> Test {
    let tasks = [service("api", &[], false, AT_START), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![serving()], vec![pass(10)]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(
        names(&outcome),
        [
            "started 0 @0",
            "ready 0 @0",
            "started 1 @0",
            "finished 1 Ok @10",
            "terminate 0 Done @10",
            "finished 0 Stopped @10",
        ]
    );
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_dependant_waits_for_the_probe_and_ready_is_told_once_in_order() -> Test {
    let tasks = [service("api", &[], false, probe(1000)), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![ready_after(50)], vec![pass(10)]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(
        names(&outcome),
        [
            "started 0 @0",
            "ready 0 @50",
            "started 1 @50",
            "finished 1 Ok @60",
            "terminate 0 Done @60",
            "finished 0 Stopped @60",
        ]
    );
    let readies = fake
        .told
        .iter()
        .filter(|e| matches!(e, Event::Ready { .. }))
        .count();
    assert_eq!(readies, 1);
    assert_eq!(start_time(&fake, 1), Some(50));
    Ok(())
}

#[test]
fn a_failed_readiness_ends_the_service_failed_and_skips_its_dependants() -> Test {
    let tasks = [
        service("api", &[], false, probe(1000)),
        task("test", &[0]),
        task("report", &[1]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![vec![not_ready_because("port 8080 refused")], vec![pass(10)]],
    );
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(
        outcome.reports.first().and_then(|r| r.failure.clone()),
        Some(AttemptEnd::Failed("port 8080 refused".to_owned()))
    );
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert_eq!(
        state(&outcome, 2),
        Some(State::Skipped(Skip::Blocked { by: 0 }))
    );
    assert!(fake.starts.iter().all(|(_, task, _)| *task == 0));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_service_not_ready_in_time_is_stopped_and_times_out_after_the_grace_and_kill() -> Test {
    let tasks = [service("api", &[], false, probe(100)), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![stubborn(never_ready())]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(
        names(&outcome),
        [
            "started 0 @0",
            "terminate 0 Timeout @100",
            "kill 0 @150",
            "finished 0 TimedOut @150",
            "finished 1 Skipped(Blocked { by: 0 }) @150",
        ]
    );
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn the_readiness_timeout_only_counts_until_the_service_is_ready() -> Test {
    // Ready at 30, a timeout of 100: it is still running at 500, when Ctrl-C comes.
    let tasks = [service("api", &[], true, probe(100)), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![ready_after(30)], vec![pass(10)]]);
    fake.interrupts.push(500);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert!(!names(&outcome).iter().any(|n| n.contains("Timeout")));
    Ok(())
}

// S2: the lifetime of a service.

#[test]
fn a_service_is_stopped_when_its_last_dependant_has_ended() -> Test {
    let tasks = [
        service("api", &[], false, AT_START),
        task("fast", &[0]),
        task("slow", &[0]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![vec![serving()], vec![pass(10)], vec![pass(40)]],
    );
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    let events = names(&outcome);
    assert!(
        events.contains(&"terminate 0 Done @40".to_owned()),
        "{events:?}"
    );
    assert!(!events.iter().any(|e| e.contains("Done @10")), "{events:?}");
    assert_eq!(state(&outcome, 0), Some(State::Stopped));
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_skipped_dependant_counts_as_ended_for_the_service() -> Test {
    // `bad` fails; under `--continue` the service still runs for `ok`, and `needs_bad` is
    // skipped: the service stops when `ok` has ended and `needs_bad` has been skipped.
    let tasks = [
        service("api", &[], false, AT_START),
        task("bad", &[]),
        task("needs_bad", &[0, 1]),
        task("ok", &[0]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![
            vec![serving()],
            vec![fail(10)],
            vec![pass(1)],
            vec![pass(30)],
        ],
    );
    let outcome = go(&tasks, 4, OnFailure::Continue, &mut fake)?;
    assert_eq!(
        state(&outcome, 2),
        Some(State::Skipped(Skip::Blocked { by: 1 }))
    );
    assert_eq!(state(&outcome, 3), Some(State::Ok));
    assert_eq!(state(&outcome, 0), Some(State::Stopped));
    assert!(names(&outcome).contains(&"terminate 0 Done @30".to_owned()));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_service_nothing_needs_is_stopped_once_it_is_ready() -> Test {
    let tasks = [service("api", &[], false, probe(1000))];
    let mut fake = Fake::new(&tasks, 4, vec![vec![ready_after(20)]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(
        names(&outcome),
        [
            "started 0 @0",
            "ready 0 @20",
            "terminate 0 Done @20",
            "finished 0 Stopped @20",
        ]
    );
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_held_service_runs_until_ctrl_c() -> Test {
    let tasks = [service("dev", &[], true, AT_START), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![serving()], vec![pass(10)]]);
    fake.interrupts.push(1000);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert!(outcome.interrupted);
    assert_eq!(outcome.exit_code(), 130);
    let events = names(&outcome);
    assert!(
        events.contains(&"terminate 0 Interrupt @1000".to_owned()),
        "{events:?}"
    );
    assert!(!events.iter().any(|e| e.contains("Done")), "{events:?}");
    Ok(())
}

#[test]
fn a_service_that_exits_by_itself_has_failed_and_is_not_retried() -> Test {
    let mut api = service("api", &[], false, AT_START);
    api.retries = 2;
    let tasks = [api, task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![exits_after(0, 300)], vec![pass(500)]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    let report = outcome.reports.first().ok_or("no report")?;
    assert_eq!(report.state, State::Failed);
    assert_eq!(report.attempts, 1);
    assert_eq!(
        report.failure,
        Some(AttemptEnd::Failed("exit 3".to_owned()))
    );
    // The task that was running goes on to its end.
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_service_takes_its_slots_for_as_long_as_it_runs() -> Test {
    // One slot: the service is stopped, as nothing needs it, before the next task starts.
    let tasks = [service("a-api", &[], false, AT_START), task("x", &[])];
    let mut fake = Fake::new(&tasks, 1, vec![vec![serving()], vec![pass(5)]]);
    let outcome = go(&tasks, 1, OnFailure::Stop, &mut fake)?;
    assert_eq!(
        names(&outcome),
        [
            "started 0 @0",
            "ready 0 @0",
            "terminate 0 Done @0",
            "finished 0 Stopped @0",
            "started 1 @0",
            "finished 1 Ok @5",
        ]
    );
    Ok(())
}

#[test]
fn a_held_service_keeps_its_slot_from_a_task_that_waits_for_one() -> Test {
    let tasks = [service("dev", &[], true, AT_START), task("x", &[])];
    let mut fake = Fake::new(&tasks, 1, vec![vec![serving()], vec![pass(5)]]);
    fake.interrupts.push(100);
    let outcome = go(&tasks, 1, OnFailure::Stop, &mut fake)?;
    assert_eq!(start_time(&fake, 1), None);
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    Ok(())
}

#[test]
fn a_dependant_that_can_never_get_a_slot_fails_instead_of_waiting_for_ever() -> Test {
    let tasks = [service("api", &[], false, AT_START), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 1, vec![vec![serving()], vec![pass(5)]]);
    let outcome = go(&tasks, 1, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 1), Some(State::Failed));
    assert!(matches!(
        outcome.reports.get(1).and_then(|r| r.failure.clone()),
        Some(AttemptEnd::NotStarted(_))
    ));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

// S3: failures and `--continue`.

#[test]
fn under_stop_a_failure_stops_the_services_and_nothing_new_starts() -> Test {
    let tasks = [
        service("dev", &[], true, AT_START),
        task("bad", &[]),
        task("slow", &[]),
        task("after", &[2]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![
            vec![serving()],
            vec![fail(10)],
            vec![pass(100)],
            vec![pass(1)],
        ],
    );
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert!(names(&outcome).contains(&"terminate 0 FailFast @10".to_owned()));
    // The task that was running finishes; the one behind it never starts.
    assert_eq!(state(&outcome, 2), Some(State::Ok));
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::AfterFailure { by: 1 }))
    );
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn under_continue_the_services_keep_running_and_independent_tasks_run() -> Test {
    let tasks = [
        service("api", &[], false, AT_START),
        task("bad", &[]),
        task("test", &[0]),
        task("lint", &[1]),
        task("free", &[]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![
            vec![serving()],
            vec![fail(10)],
            vec![pass(100)],
            vec![pass(1)],
            vec![pass(20)],
        ],
    );
    let outcome = go(&tasks, 4, OnFailure::Continue, &mut fake)?;
    let events = names(&outcome);
    assert!(!events.iter().any(|e| e.contains("FailFast")), "{events:?}");
    assert_eq!(state(&outcome, 2), Some(State::Ok));
    assert_eq!(state(&outcome, 4), Some(State::Ok));
    assert_eq!(
        state(&outcome, 3),
        Some(State::Skipped(Skip::Blocked { by: 1 }))
    );
    assert_eq!(state(&outcome, 0), Some(State::Stopped));
    assert!(
        events.contains(&"terminate 0 Done @100".to_owned()),
        "{events:?}"
    );
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn under_fail_fast_the_services_are_stopped_as_the_tasks_are() -> Test {
    let tasks = [
        service("dev", &[], true, AT_START),
        task("bad", &[]),
        task("slow", &[]),
    ];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![vec![serving()], vec![fail(10)], vec![pass(100)]],
    );
    let outcome = go(&tasks, 4, OnFailure::FailFast, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(state(&outcome, 2), Some(State::Interrupted));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

#[test]
fn a_service_that_fails_stops_the_other_services_under_stop() -> Test {
    let tasks = [
        service("a", &[], true, AT_START),
        service("b", &[], true, AT_START),
    ];
    let mut fake = Fake::new(&tasks, 4, vec![vec![exits_after(0, 40)], vec![serving()]]);
    let outcome = go(&tasks, 4, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Failed));
    assert_eq!(state(&outcome, 1), Some(State::Interrupted));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}

fn one_step(tasks: Vec<usize>) -> Step {
    Step {
        workflow: "ci".to_owned(),
        id: "e2e".to_owned(),
        gate: false,
        tasks,
        needs: Vec::new(),
        skip: None,
    }
}

#[test]
fn a_step_with_a_service_task_succeeds_when_the_service_is_stopped() -> Test {
    let tasks = [service("api", &[], false, AT_START), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 4, vec![vec![serving()], vec![pass(10)]]);
    let outcome = run_steps(
        &tasks,
        &[one_step(vec![0, 1])],
        &common::options(4, OnFailure::Stop),
        &mut fake,
    )?;
    assert_eq!(state(&outcome.outcome, 0), Some(State::Stopped));
    assert_eq!(
        outcome.steps.first().map(|s| s.state),
        Some(StepState::Success)
    );
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_step_that_waits_for_a_step_with_a_service_starts_after_it_has_stopped() -> Test {
    let tasks = [
        service("api", &[], false, AT_START),
        task("test", &[0]),
        task("deploy", &[]),
    ];
    let mut second = one_step(vec![2]);
    second.id = "deploy".to_owned();
    second.needs = vec![0];
    let mut fake = Fake::new(
        &tasks,
        4,
        vec![vec![serving()], vec![pass(10)], vec![pass(5)]],
    );
    let outcome = run_steps(
        &tasks,
        &[one_step(vec![0, 1]), second],
        &common::options(4, OnFailure::Stop),
        &mut fake,
    )?;
    assert_eq!(state(&outcome.outcome, 2), Some(State::Ok));
    assert!(start_time(&fake, 2) >= Some(10));
    assert_eq!(outcome.outcome.exit_code(), 0);
    Ok(())
}

// Review of MIS-0121 (B1): `--continue` with one slot, a dependant that cannot get the slot the
// service holds, must end the run: the dependant fails and the service, which nothing needs
// any more, is stopped.

#[test]
fn continue_with_one_slot_fails_the_dependant_and_stops_the_service() -> Test {
    let tasks = [service("api", &[], false, AT_START), task("test", &[0])];
    let mut fake = Fake::new(&tasks, 1, vec![vec![serving()], vec![pass(10)]]);
    let outcome = go(&tasks, 1, OnFailure::Continue, &mut fake)?;
    assert_eq!(state(&outcome, 1), Some(State::Failed));
    assert_eq!(state(&outcome, 0), Some(State::Stopped));
    assert_eq!(outcome.exit_code(), 1);
    Ok(())
}
