//! Milestone J2 of MIS-0055 (DEC-0063 1, 2): a task that ends without a process. The executor
//! is asked once, when a task is ready, whether it restores the task's result; when it does, the
//! task ends `ok` with no attempt, takes no slot of `--jobs`, and its dependants start after it
//! as after any success. The scheduler stays pure: a fake executor with a fake clock.

use std::collections::BTreeMap;

use codebase_run::{
    Event, Executor, Exit, Millis, OnFailure, Options, Outcome, State, Step, Stop, Task, Wake, run,
    run_steps, summary,
};

#[derive(Default)]
struct Fake {
    now: Millis,
    /// The tasks whose result is restored, and how long a restore takes.
    restored: BTreeMap<usize, Millis>,
    /// Every task the executor was asked about, in order.
    asked: Vec<usize>,
    started: Vec<usize>,
    /// The tasks that run, and how long.
    duration: Millis,
    running: BTreeMap<u32, (Millis, usize)>,
    next: u32,
    jobs: u32,
    used: u32,
    violations: Vec<String>,
}

impl Executor for Fake {
    type Handle = u32;

    fn now(&mut self) -> Millis {
        self.now
    }

    fn restore(&mut self, task: usize) -> bool {
        self.asked.push(task);
        match self.restored.get(&task) {
            Some(took) => {
                self.now += took;
                true
            }
            None => false,
        }
    }

    fn start(&mut self, task: usize, _attempt: u32) -> Result<u32, String> {
        if self.restored.contains_key(&task) {
            self.violations.push(format!(
                "a process was started for the restored task {task}"
            ));
        }
        if self.used >= self.jobs {
            self.violations
                .push(format!("task {task} started with every slot taken"));
        }
        self.used += 1;
        self.started.push(task);
        self.next += 1;
        self.running
            .insert(self.next, (self.now + self.duration, task));
        Ok(self.next)
    }

    fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
        if self
            .running
            .get(handle)
            .is_none_or(|(end, _)| *end > self.now)
        {
            return None;
        }
        self.running.remove(handle);
        self.used -= 1;
        Some(Exit::Success)
    }

    fn terminate(&mut self, _handle: &mut u32, _why: Stop) {}

    fn kill(&mut self, _handle: &mut u32) {}

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        let next_end = self.running.values().map(|(end, _)| *end).min();
        match [until, next_end].into_iter().flatten().min() {
            Some(next) => self.now = self.now.max(next),
            None => {
                self.violations
                    .push("the scheduler waits forever".to_owned());
                self.now += 1_000_000;
            }
        }
        Wake {
            now: self.now,
            interrupts: 0,
        }
    }
}

fn tasks(specs: &[(&str, &[usize])]) -> Vec<Task> {
    specs
        .iter()
        .map(|(id, needs)| {
            let (project, name) = id.split_once('#').unwrap_or((id, ""));
            Task {
                project: project.to_owned(),
                name: name.to_owned(),
                needs: needs.to_vec(),
                cpus: 1,
                retries: 0,
                timeout: None,
                ..Task::default()
            }
        })
        .collect()
}

fn options(jobs: u32) -> Options {
    Options {
        jobs,
        on_failure: OnFailure::Stop,
        kill_grace: 50,
        record_events: true,
    }
}

fn go(tasks: &[Task], fake: &mut Fake) -> Outcome {
    fake.jobs = options(fake.jobs.max(1)).jobs;
    let result = run(tasks, &options(fake.jobs), fake);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fake.violations, Vec::<String>::new());
    result.unwrap_or(Outcome {
        reports: Vec::new(),
        interrupted: false,
        events: Vec::new(),
    })
}

fn at_of_finished(outcome: &Outcome, task: usize) -> Option<Millis> {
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
fn a_restored_task_ends_ok_with_no_attempt_and_no_process() {
    let plan = tasks(&[("a#build", &[])]);
    let mut fake = Fake {
        jobs: 1,
        restored: BTreeMap::from([(0, 30)]),
        ..Fake::default()
    };
    let outcome = go(&plan, &mut fake);
    let report = &outcome.reports[0];
    assert_eq!(report.state, State::Ok);
    assert_eq!(report.attempts, 0);
    assert_eq!(report.duration, 30, "the time the restore took");
    assert!(fake.started.is_empty());
    // It has no attempt: no Started and no Ended, only its end.
    assert!(!outcome.events.iter().any(|e| matches!(
        e,
        Event::Started { .. } | Event::Ended { .. } | Event::Retry { .. }
    )));
    assert_eq!(at_of_finished(&outcome, 0), Some(30));
    assert_eq!(outcome.exit_code(), 0);
    assert_eq!(
        summary(&["a#build".to_owned()], &outcome),
        "ok          a#build  cached  0.0s\n1 task: 1 ok, 0 flaky, 0 failed, 0 timed out, 0 skipped, 0 interrupted\n"
    );
}

#[test]
fn a_restored_task_takes_no_slot_of_jobs() {
    // One slot, held by a task that runs 1000 ms: the restored task, ready at the same time,
    // does not wait for it.
    let plan = tasks(&[("a#slow", &[]), ("b#cached", &[])]);
    let mut fake = Fake {
        jobs: 1,
        duration: 1000,
        restored: BTreeMap::from([(1, 5)]),
        ..Fake::default()
    };
    let outcome = go(&plan, &mut fake);
    assert_eq!(at_of_finished(&outcome, 1), Some(5));
    assert!(at_of_finished(&outcome, 0).is_some_and(|at| at >= 1000));
    assert_eq!(fake.started, vec![0]);
    assert!(outcome.reports.iter().all(|r| r.state == State::Ok));
    assert_eq!(outcome.reports[1].attempts, 0);
    assert_eq!(outcome.reports[0].attempts, 1);
}

#[test]
fn the_dependants_of_a_restored_task_start_after_it() {
    let plan = tasks(&[("a#build", &[]), ("a#test", &[0]), ("a#lint", &[1])]);
    let mut fake = Fake {
        jobs: 1,
        duration: 100,
        restored: BTreeMap::from([(0, 10)]),
        ..Fake::default()
    };
    let outcome = go(&plan, &mut fake);
    assert_eq!(fake.started, vec![1, 2]);
    assert_eq!(at_of_finished(&outcome, 0), Some(10));
    // `test` starts once `build` ended, `lint` after `test`.
    assert_eq!(at_of_finished(&outcome, 1), Some(110));
    assert_eq!(at_of_finished(&outcome, 2), Some(210));
    assert!(outcome.reports.iter().all(|r| r.state == State::Ok));
}

#[test]
fn each_ready_task_is_asked_once_and_never_before_its_needs_ended() {
    let plan = tasks(&[("a#one", &[]), ("a#two", &[0]), ("b#three", &[])]);
    let mut fake = Fake {
        jobs: 2,
        duration: 50,
        ..Fake::default()
    };
    let outcome = go(&plan, &mut fake);
    let mut asked = fake.asked.clone();
    asked.sort_unstable();
    assert_eq!(asked, vec![0, 1, 2], "asked once each: {:?}", fake.asked);
    // `two` was asked after `one` had finished.
    let position = |task: usize| fake.asked.iter().position(|t| *t == task);
    assert!(position(0) < position(1));
    assert!(at_of_finished(&outcome, 0).is_some());
    assert!(outcome.reports.iter().all(|r| r.attempts == 1));
}

#[test]
fn a_run_that_stopped_restores_nothing_more() {
    // `a` fails: nothing starts after it without --continue, and a task not asked yet is not
    // restored either.
    struct Failing(Fake);
    impl Executor for Failing {
        type Handle = u32;
        fn now(&mut self) -> Millis {
            self.0.now()
        }
        fn restore(&mut self, task: usize) -> bool {
            self.0.restore(task)
        }
        fn start(&mut self, task: usize, attempt: u32) -> Result<u32, String> {
            self.0.start(task, attempt)
        }
        fn poll(&mut self, handle: &mut u32) -> Option<Exit> {
            self.0
                .poll(handle)
                .map(|_| Exit::Failure("exit 1".to_owned()))
        }
        fn terminate(&mut self, handle: &mut u32, why: Stop) {
            self.0.terminate(handle, why);
        }
        fn kill(&mut self, handle: &mut u32) {
            self.0.kill(handle);
        }
        fn wait(&mut self, until: Option<Millis>) -> Wake {
            self.0.wait(until)
        }
    }
    let plan = tasks(&[("a#fail", &[]), ("b#later", &[0])]);
    let mut fake = Failing(Fake {
        jobs: 1,
        duration: 10,
        restored: BTreeMap::from([(1, 1)]),
        ..Fake::default()
    });
    let result = run(&plan, &options(1), &mut fake);
    let outcome = result.unwrap_or(Outcome {
        reports: Vec::new(),
        interrupted: false,
        events: Vec::new(),
    });
    assert_eq!(outcome.reports[0].state, State::Failed);
    assert!(matches!(outcome.reports[1].state, State::Skipped(_)));
    assert_eq!(fake.0.asked, vec![0], "a blocked task is not asked");
}

#[test]
fn a_step_of_restored_tasks_succeeds_and_has_a_duration() {
    let plan = tasks(&[("a#build", &[]), ("b#build", &[])]);
    let steps = vec![Step {
        workflow: "check".to_owned(),
        id: "build".to_owned(),
        gate: false,
        tasks: vec![0, 1],
        needs: Vec::new(),
        skip: None,
    }];
    let mut fake = Fake {
        jobs: 2,
        restored: BTreeMap::from([(0, 7), (1, 8)]),
        ..Fake::default()
    };
    let result = run_steps(&plan, &steps, &options(2), &mut fake);
    let stepped = result.unwrap_or_else(|e| unreachable_plan(&e.to_string()));
    assert_eq!(
        stepped.steps[0].state,
        codebase_run::StepState::Success,
        "{:?}",
        stepped.steps[0]
    );
    assert!(!stepped.steps[0].flaky);
    assert_eq!(stepped.steps[0].duration, Some(15));
    assert!(fake.started.is_empty());
}

fn unreachable_plan(why: &str) -> codebase_run::StepOutcome {
    assert!(why.is_empty(), "the plan was refused: {why}");
    codebase_run::StepOutcome {
        outcome: Outcome {
            reports: Vec::new(),
            interrupted: false,
            events: Vec::new(),
        },
        steps: Vec::new(),
    }
}
