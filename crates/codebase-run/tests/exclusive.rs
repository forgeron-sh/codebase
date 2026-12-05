//! Milestone S4 acceptance check (MIS-0121): an exclusive task runs alone.
//!
//! Ready tasks are taken by the length of the chain below them, then by name: the names here
//! are chosen so that the order is the one each case describes.

mod common;

use std::error::Error;

use codebase_run::{OnFailure, Readiness, Skip, State};

use common::{Fake, exclusive, fail, go, names, pass, service, serving, start_time, state, task};

type Test = Result<(), Box<dyn Error>>;

#[test]
fn an_exclusive_task_waits_for_every_running_task_and_nothing_starts_while_it_runs() -> Test {
    let tasks = [
        task("a", &[]),
        task("b", &[]),
        exclusive("solo", &[]),
        task("d", &[1]),
        task("z", &[0]),
    ];
    let mut fake = Fake::new(
        &tasks,
        8,
        vec![
            vec![pass(30)],
            vec![pass(10)],
            vec![pass(20)],
            vec![pass(5)],
            vec![pass(5)],
        ],
    );
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    // `d` is ready at 10 and runs beside `a`; `solo` waits for both and starts at 30 with
    // nothing running; `z`, ready at 30, waits for it to end at 50.
    assert_eq!(start_time(&fake, 3), Some(10));
    assert_eq!(start_time(&fake, 2), Some(30));
    assert!(
        fake.starts
            .iter()
            .any(|(_, task, before)| *task == 2 && before.is_empty())
    );
    assert_eq!(start_time(&fake, 4), Some(50));
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_ready_exclusive_task_is_not_passed_by_the_tasks_behind_it() -> Test {
    // `solo` ranks first and runs alone; the others wait for it to end.
    let tasks = [exclusive("solo", &[]), task("z1", &[]), task("z2", &[])];
    let mut fake = Fake::new(
        &tasks,
        8,
        vec![vec![pass(20)], vec![pass(5)], vec![pass(5)]],
    );
    go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    for (at, task, before) in &fake.starts {
        if *task == 0 {
            assert!(before.is_empty(), "solo started beside {before:?}");
        } else {
            assert!(*at >= 20, "task {task} started at {at}, while solo ran");
        }
    }
    Ok(())
}

#[test]
fn two_exclusive_tasks_never_overlap() -> Test {
    let tasks = [exclusive("one", &[]), exclusive("two", &[]), task("z", &[])];
    let mut fake = Fake::new(
        &tasks,
        8,
        vec![vec![pass(20)], vec![pass(20)], vec![pass(5)]],
    );
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    for (_, task, before) in &fake.starts {
        if *task < 2 {
            assert!(
                before.is_empty(),
                "exclusive {task} started beside {before:?}"
            );
        }
    }
    assert_eq!(start_time(&fake, 0), Some(0));
    assert_eq!(start_time(&fake, 1), Some(20));
    assert_eq!(start_time(&fake, 2), Some(40));
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}

#[test]
fn a_retry_of_the_exclusive_task_lets_no_other_task_in_between() -> Test {
    let mut solo = exclusive("solo", &[]);
    solo.retries = 1;
    let tasks = [solo, task("z", &[])];
    let mut fake = Fake::new(&tasks, 8, vec![vec![fail(10), pass(10)], vec![pass(5)]]);
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Flaky));
    // `z` starts after the last attempt of `solo`, which ends at 20.
    assert_eq!(start_time(&fake, 1), Some(20));
    Ok(())
}

#[test]
fn an_interrupted_run_skips_the_exclusive_task_like_any_other() -> Test {
    let tasks = [task("a", &[]), exclusive("solo", &[])];
    let mut fake = Fake::new(&tasks, 8, vec![vec![pass(100)], vec![pass(10)]]);
    fake.interrupts.push(50);
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 0), Some(State::Interrupted));
    assert_eq!(
        state(&outcome, 1),
        Some(State::Skipped(Skip::AfterInterrupt))
    );
    assert_eq!(outcome.exit_code(), 130);
    Ok(())
}

#[test]
fn an_exclusive_task_waits_for_a_service_to_stop() -> Test {
    // `api` is stopped once `test` has ended; `solo` needs neither and starts after.
    let tasks = [
        service("api", &[], false, Readiness::AtStart),
        task("test", &[0]),
        exclusive("solo", &[]),
    ];
    let mut fake = Fake::new(
        &tasks,
        8,
        vec![vec![serving()], vec![pass(10)], vec![pass(5)]],
    );
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    let events = names(&outcome);
    let stopped = events
        .iter()
        .position(|e| e.starts_with("finished 0 Stopped"))
        .ok_or("the service did not stop")?;
    let solo = events
        .iter()
        .position(|e| e.starts_with("started 2"))
        .ok_or("solo did not start")?;
    assert!(stopped < solo, "{events:?}");
    Ok(())
}

#[test]
fn an_exclusive_task_may_start_beside_the_service_it_needs() -> Test {
    // It could never start otherwise: the service stops only once the task has ended.
    let tasks = [
        service("api", &[], false, Readiness::AtStart),
        exclusive("e2e", &[0]),
    ];
    let mut fake = Fake::new(&tasks, 8, vec![vec![serving()], vec![pass(10)]]);
    let outcome = go(&tasks, 8, OnFailure::Stop, &mut fake)?;
    assert_eq!(state(&outcome, 1), Some(State::Ok));
    assert_eq!(state(&outcome, 0), Some(State::Stopped));
    assert_eq!(outcome.exit_code(), 0);
    Ok(())
}
