//! Milestone J1 acceptance check (MIS-0041): the run as a JSON document, `codebase-run/1`.
//!
//! The document is built from a scheduler outcome and what the binary saw of each attempt; it
//! names every task in the order of the summary with its state, its attempts and how each
//! ended, why a skipped task did not start, and validates against the committed schema, which
//! is the generated one.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_run::document::{
    CacheResult, ReportFile, ReportStatus, Seen, TestAttempt, TestCase, TestOutcome, TestTotals,
    Tests, document, run_json_schema, to_json,
};
use codebase_run::{AttemptEnd, Outcome, Report, Skip, State};
use serde_json::{Value, json};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn report(state: State, attempts: u32, failure: Option<AttemptEnd>) -> Report {
    Report {
        state,
        attempts,
        duration: 1_234,
        failure,
        waited: 0,
        waiting_for: None,
    }
}

fn seen(id: &str, ends: Vec<AttemptEnd>) -> Seen {
    let (project, task) = id.split_once('#').unwrap_or(("", id));
    Seen {
        id: id.to_owned(),
        project: (!project.is_empty()).then(|| project.to_owned()),
        task: task.to_owned(),
        ends,
        tests: None,
    }
}

/// A run of five tasks: ok, flaky (exit 1, then ok), failed, timed out, and one skipped
/// because it needs the failed one; plus the built-in step first.
fn five() -> (Vec<Seen>, Outcome) {
    let failed = AttemptEnd::Failed("exit 3".to_owned());
    let outcome = Outcome {
        reports: vec![
            report(State::Ok, 1, None),
            report(State::Ok, 1, None),
            report(
                State::Flaky,
                2,
                Some(AttemptEnd::Failed("exit 1".to_owned())),
            ),
            report(State::Failed, 1, Some(failed.clone())),
            report(State::TimedOut, 1, Some(AttemptEnd::TimedOut)),
            Report {
                duration: 0,
                ..report(State::Skipped(Skip::Blocked { by: 3 }), 0, None)
            },
        ],
        interrupted: false,
        events: Vec::new(),
    };
    let seen = vec![
        seen("codebase:check", vec![AttemptEnd::Succeeded]),
        seen("packages/a#fine", vec![AttemptEnd::Succeeded]),
        seen(
            "packages/a#flaky",
            vec![
                AttemptEnd::Failed("exit 1".to_owned()),
                AttemptEnd::Succeeded,
            ],
        ),
        seen("packages/a#broken", vec![failed]),
        seen("packages/a#slow", vec![AttemptEnd::TimedOut]),
        seen("packages/a#blocked", Vec::new()),
    ];
    (seen, outcome)
}

#[test]
fn every_task_has_its_state_attempts_and_ends() -> Test {
    let (seen, outcome) = five();
    let targets = vec!["fine".to_owned(), "flaky".to_owned()];
    let value: Value = serde_json::from_str(&to_json(&document(&targets, &seen, &outcome)))?;
    assert_eq!(value["schema"], "codebase-run/1");
    assert_eq!(value["targets"], json!(["fine", "flaky"]));
    assert_eq!(value["exit_code"], 1);
    assert_eq!(value["interrupted"], false);
    assert_eq!(
        value["totals"],
        json!({"tasks": 6, "ok": 2, "flaky": 1, "failed": 1, "timed_out": 1, "skipped": 1, "interrupted": 0})
    );
    let tasks = value["tasks"].as_array().ok_or("no tasks")?;
    assert_eq!(tasks.len(), 6);
    // The built-in step: no project.
    assert_eq!(
        tasks[0],
        json!({"id": "codebase:check", "task": "codebase:check", "state": "ok", "attempts": 1,
               "ends": [{"attempt": 1, "end": {"kind": "ok"}}], "duration_ms": 1234})
    );
    assert_eq!(
        tasks[2],
        json!({"id": "packages/a#flaky", "project": "packages/a", "task": "flaky",
               "state": "flaky", "attempts": 2,
               "ends": [{"attempt": 1, "end": {"kind": "exit", "code": 1}},
                        {"attempt": 2, "end": {"kind": "ok"}}],
               "duration_ms": 1234})
    );
    assert_eq!(tasks[3]["state"], "failed");
    assert_eq!(
        tasks[3]["ends"],
        json!([{"attempt": 1, "end": {"kind": "exit", "code": 3}}])
    );
    assert_eq!(tasks[4]["state"], "timed_out");
    assert_eq!(
        tasks[4]["ends"],
        json!([{"attempt": 1, "end": {"kind": "timed_out"}}])
    );
    assert_eq!(
        tasks[5],
        json!({"id": "packages/a#blocked", "project": "packages/a", "task": "blocked",
               "state": "skipped", "attempts": 0, "ends": [],
               "skipped": {"reason": "blocked", "by": "packages/a#broken"},
               "duration_ms": 0})
    );
    // No `tests` on a task without reports, no wait on a task that did not wait.
    assert!(tasks.iter().all(|t| t.get("tests").is_none()));
    assert!(tasks.iter().all(|t| t.get("waited_ms").is_none()));
    Ok(())
}

#[test]
fn every_end_and_every_skip_has_its_form() -> Test {
    let outcome = Outcome {
        reports: vec![
            report(State::Interrupted, 1, None),
            report(
                State::Failed,
                3,
                Some(AttemptEnd::NotStarted("no slot".to_owned())),
            ),
            Report {
                waited: 4_100,
                waiting_for: Some("heavy".to_owned()),
                ..report(State::Skipped(Skip::AfterInterrupt), 0, None)
            },
            report(State::Skipped(Skip::AfterFailure { by: 1 }), 0, None),
            Report {
                waited: 300,
                waiting_for: Some("heavy".to_owned()),
                ..report(State::Ok, 1, None)
            },
        ],
        interrupted: true,
        events: Vec::new(),
    };
    let seen = vec![
        seen("p#stopped", vec![AttemptEnd::Stopped]),
        seen(
            "p#odd",
            vec![
                AttemptEnd::Failed("signal 9".to_owned()),
                AttemptEnd::Failed("could not be started".to_owned()),
                AttemptEnd::NotStarted("no slot".to_owned()),
            ],
        ),
        seen("p#waiting", Vec::new()),
        seen("p#after", Vec::new()),
        seen("p#waited", vec![AttemptEnd::Succeeded]),
    ];
    let value: Value = serde_json::from_str(&to_json(&document(&[], &seen, &outcome)))?;
    assert_eq!(value["exit_code"], 130);
    assert_eq!(value["interrupted"], true);
    let tasks = &value["tasks"];
    assert_eq!(tasks[0]["state"], "interrupted");
    assert_eq!(tasks[0]["ends"][0]["end"], json!({"kind": "stopped"}));
    assert_eq!(
        tasks[1]["ends"],
        json!([
            {"attempt": 1, "end": {"kind": "signal", "signal": 9}},
            {"attempt": 2, "end": {"kind": "failed", "detail": "could not be started"}},
            {"attempt": 3, "end": {"kind": "not_started", "reason": "no slot"}},
        ])
    );
    assert_eq!(tasks[2]["skipped"], json!({"reason": "after_interrupt"}));
    assert_eq!(tasks[2]["waiting_for"], "heavy");
    assert_eq!(tasks[2]["waited_ms"], 4_100);
    assert_eq!(
        tasks[3]["skipped"],
        json!({"reason": "after_failure", "by": "p#odd"})
    );
    assert_eq!(tasks[4]["waited_ms"], 300);
    assert_eq!(tasks[4]["waiting_for"], "heavy");
    Ok(())
}

fn tests_of_a_task() -> Tests {
    let cases = vec![
        TestCase {
            suites: vec!["math.test.js".to_owned()],
            classname: "math.test.js".to_owned(),
            name: "math > adds".to_owned(),
            occurrence: 0,
            outcome: TestOutcome::Passed,
            attempts: vec![TestAttempt {
                attempt: 1,
                outcome: TestOutcome::Passed,
            }],
            message: None,
        },
        TestCase {
            suites: vec!["math.test.js".to_owned()],
            classname: "math.test.js".to_owned(),
            name: "math > fails once then passes".to_owned(),
            occurrence: 0,
            outcome: TestOutcome::Flaky,
            attempts: vec![
                TestAttempt {
                    attempt: 1,
                    outcome: TestOutcome::Failed,
                },
                TestAttempt {
                    attempt: 2,
                    outcome: TestOutcome::Passed,
                },
            ],
            message: Some("first attempt fails".to_owned()),
        },
    ];
    Tests {
        reports: vec![
            ReportFile {
                path: "packages/a/reports/junit.xml".to_owned(),
                attempt: 1,
                status: ReportStatus::Read,
                error: None,
                code: None,
            },
            ReportFile {
                path: "packages/a/reports/*.xml".to_owned(),
                attempt: 2,
                status: ReportStatus::Error,
                error: Some("no file matches".to_owned()),
                code: Some("CBK-0561".to_owned()),
            },
        ],
        totals: TestTotals::of(&cases),
        cases,
    }
}

#[test]
fn the_tests_of_a_task_with_reports_are_in_its_entry() -> Test {
    let (mut seen, outcome) = five();
    if let Some(flaky) = seen.get_mut(2) {
        flaky.tests = Some(tests_of_a_task());
    }
    let value: Value = serde_json::from_str(&to_json(&document(&[], &seen, &outcome)))?;
    let tests = &value["tasks"][2]["tests"];
    assert_eq!(
        tests["totals"],
        json!({"tests": 2, "passed": 1, "failed": 0, "skipped": 0, "flaky": 1})
    );
    assert_eq!(tests["cases"][1]["outcome"], "flaky");
    assert_eq!(
        tests["cases"][1]["attempts"],
        json!([{"attempt": 1, "outcome": "failed"}, {"attempt": 2, "outcome": "passed"}])
    );
    assert_eq!(tests["cases"][1]["message"], "first attempt fails");
    assert!(tests["cases"][0].get("message").is_none());
    assert_eq!(
        tests["reports"][0],
        json!({"path": "packages/a/reports/junit.xml", "attempt": 1, "status": "read"})
    );
    assert_eq!(tests["reports"][1]["status"], "error");
    assert_eq!(tests["reports"][1]["code"], "CBK-0561");
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-run-1.json"))?;
    assert_eq!(
        committed.replace("\r\n", "\n"),
        run_json_schema(),
        "schema/codebase-run-1.json is out of date: regenerate it with \
         `cargo run -p codebase-run --example generate-run-schema > schema/codebase-run-1.json`"
    );
    Ok(())
}

#[test]
fn every_document_validates_against_the_schema() -> Test {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let (mut seen, outcome) = five();
    if let Some(flaky) = seen.get_mut(2) {
        flaky.tests = Some(tests_of_a_task());
    }
    let value: Value = serde_json::from_str(&to_json(&document(&[], &seen, &outcome)))?;
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // A field the schema does not know is refused: the schema is closed.
    let mut extra = value.clone();
    extra["surprise"] = json!(1);
    assert!(!validator.is_valid(&extra));
    Ok(())
}

/// MIS-0052: the steps of a run carry their conclusion (the GitHub word), the phrase of the
/// report as `title`, and, with `--checks github`, whether their check run was created.
fn stepped() -> (Vec<Seen>, Outcome, Vec<codebase_run::StepReport>) {
    use codebase_run::{StepReport, StepSkip, StepState};
    let (seen, outcome) = five();
    let step = |id: &str, state: StepState, duration: Option<u64>| StepReport {
        workflow: "ci".to_owned(),
        id: id.to_owned(),
        gate: false,
        tasks: vec![],
        state,
        flaky: false,
        duration,
    };
    let steps = vec![
        step("fmt", StepState::Success, Some(100)),
        step("test", StepState::Failure, Some(200)),
        step("slow", StepState::TimedOut, Some(300)),
        step("stop", StepState::Cancelled, None),
        step("docs", StepState::Skipped(StepSkip::When), None),
    ];
    (seen, outcome, steps)
}

#[test]
fn a_step_has_its_conclusion_its_title_and_posted_only_when_checks_were_asked() -> Test {
    let (seen, outcome, steps) = stepped();
    let mut doc = codebase_run::document::document_steps(&[], &seen, &outcome, &steps);
    let value: Value = serde_json::from_str(&to_json(&doc))?;
    let conclusions: Vec<&str> = value["steps"]
        .as_array()
        .ok_or("no steps")?
        .iter()
        .filter_map(|s| s["conclusion"].as_str())
        .collect();
    assert_eq!(
        conclusions,
        ["success", "failure", "timed_out", "cancelled", "skipped"]
    );
    assert!(value["steps"][0].get("title").is_none());
    assert!(value["steps"][0].get("posted").is_none());
    let titles: Vec<String> = ["a", "b", "c", "d", "e"].map(str::to_owned).to_vec();
    doc.set_step_titles(&titles);
    doc.set_step_posted(&[true, true, false, true, false]);
    let value: Value = serde_json::from_str(&to_json(&doc))?;
    assert_eq!(value["steps"][1]["title"], "b");
    assert_eq!(value["steps"][2]["posted"], false);
    assert_eq!(value["steps"][3]["posted"], true);
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // A run with no steps has none of it.
    let plain: Value = serde_json::from_str(&to_json(&document(&[], &seen, &outcome)))?;
    assert!(plain.get("steps").is_none());
    Ok(())
}

/// MIS-0055 (DEC-0063 1): with the cache on, each task says whether it was a hit, a miss (with
/// the reason nothing was stored, if so), uncacheable or off, and why. Without the cache the document has no `cache` at all.
#[test]
fn the_cache_of_a_task_is_in_its_entry_only_when_it_was_told() -> Test {
    let (seen, outcome) = five();
    let mut doc = document(&[], &seen, &outcome);
    let plain: Value = serde_json::from_str(&to_json(&doc))?;
    assert!(
        plain["tasks"]
            .as_array()
            .ok_or("no tasks")?
            .iter()
            .all(|t| t.get("cache").is_none())
    );
    doc.set_cache(&[
        None,
        Some(CacheResult::hit("ab12")),
        Some(CacheResult::miss("cd34", None)),
        Some(CacheResult::miss("ef56", Some("the task failed"))),
        Some(CacheResult::uncacheable("it has no inputs")),
        Some(CacheResult::off("--observe runs every task")),
    ]);
    let value: Value = serde_json::from_str(&to_json(&doc))?;
    let tasks = value["tasks"].as_array().ok_or("no tasks")?;
    assert!(tasks[0].get("cache").is_none());
    assert_eq!(tasks[1]["cache"], json!({"status": "hit", "key": "ab12"}));
    assert_eq!(tasks[2]["cache"], json!({"status": "miss", "key": "cd34"}));
    assert_eq!(
        tasks[3]["cache"],
        json!({"status": "miss", "key": "ef56", "reason": "the task failed"})
    );
    assert_eq!(
        tasks[4]["cache"],
        json!({"status": "uncacheable", "reason": "it has no inputs"})
    );
    assert_eq!(
        tasks[5]["cache"],
        json!({"status": "off", "reason": "--observe runs every task"})
    );
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    Ok(())
}

/// MIS-0122: a stopped service has the state `stopped` (counted in `ok`) and `ready_ms`; the
/// schema lists both, and a document that has them validates.
#[test]
fn a_stopped_service_has_its_state_and_ready_ms_and_validates() -> Test {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let outcome = Outcome {
        reports: vec![report(State::Stopped, 1, None), report(State::Ok, 1, None)],
        interrupted: false,
        events: Vec::new(),
    };
    let seen = vec![
        seen("p#dev", vec![AttemptEnd::Stopped]),
        seen("p#test", vec![AttemptEnd::Succeeded]),
    ];
    let mut doc = document(&[], &seen, &outcome);
    doc.set_ready_ms(&[Some(1_500), None]);
    let value: Value = serde_json::from_str(&to_json(&doc))?;
    assert_eq!(value["tasks"][0]["state"], "stopped");
    assert_eq!(value["tasks"][0]["ready_ms"], 1_500);
    assert!(value["tasks"][1].get("ready_ms").is_none());
    assert_eq!(value["totals"]["ok"], 2);
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let listed = schema.to_string();
    assert!(listed.contains("\"stopped\""), "the schema lacks `stopped`");
    assert!(
        listed.contains("\"ready_ms\""),
        "the schema lacks `ready_ms`"
    );
    Ok(())
}
