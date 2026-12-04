//! Milestone J4 acceptance check (MIS-0050): `codebase run <workflow>` runs the steps of a
//! workflow written as tables as barriers (DEC-0057): no task of a step starts before the
//! steps it needs have ended and passed; a task that never starts because of that says which
//! step blocked it; a gate runs nothing and passes or fails with the steps it needs; the JSON
//! document gains `steps`, and a workflow of strings gains nothing.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Tasks `build`, `test` and `deploy` for every project, and the workflow `ci` of four steps:
/// `build`, `test` (needs `build`), the gate `ready` (needs `test`) and `ship` (needs `ready`).
/// The `build` of the project `a` is slow, so that without the barrier a `test` would print
/// before it.
fn contract(build: &str, test: &str) -> String {
    format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{build}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{test}'''\n\n[tasks.deploy]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"build\", targets = [\"build\"] }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"build\"] }},\n  {{ id = \"ready\", targets = [], needs = [\"test\"] }},\n  {{ id = \"ship\", targets = [\"deploy\"], needs = [\"ready\"] }},\n]\n",
        fx("out:deploy"),
    )
}

fn position(text: &str, needle: &str) -> Result<usize, Box<dyn Error>> {
    text.find(needle)
        .ok_or_else(|| format!("`{needle}` is not in:\n{text}").into())
}

#[test]
fn the_steps_run_in_order_and_the_document_lists_them() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new(
        "steps-order",
        &contract(&fx("sleep:400,out:build"), &fx("out:test")),
        &["a", "b"],
    )?;
    let json = repo.dir.join("run.json");
    let output = repo.run(
        &[
            "run",
            "ci",
            "--jobs",
            "8",
            "--json",
            &json.to_string_lossy(),
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    let last_build = stdout
        .match_indices("#build | ")
        .map(|(at, _)| at)
        .max()
        .ok_or("no build line")?;
    let first_test = position(&stdout, "#test | ")?;
    let last_test = stdout
        .match_indices("#test | ")
        .map(|(at, _)| at)
        .max()
        .ok_or("no test line")?;
    let first_deploy = position(&stdout, "#deploy | ")?;
    assert!(last_build < first_test, "{stdout}");
    assert!(last_test < first_deploy, "{stdout}");
    assert!(stdout.contains("6 tasks: 6 ok"), "{stdout}");

    let document: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
    let steps = document["steps"].as_array().ok_or("no steps")?;
    let ids: Vec<&str> = steps.iter().filter_map(|s| s["id"].as_str()).collect();
    assert_eq!(ids, ["build", "test", "ready", "ship"]);
    assert!(steps.iter().all(|s| s["state"] == "success"), "{steps:?}");
    assert_eq!(steps[2]["gate"], true);
    assert!(steps[2].get("duration_ms").is_none(), "{steps:?}");
    assert_eq!(steps[0]["tasks"].as_array().map(Vec::len), Some(2));
    Ok(())
}

#[test]
fn a_failed_step_blocks_what_follows_and_the_summary_names_it() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new(
        "steps-failed",
        &contract(&fx("out:build"), &fx("exit:3")),
        &["a"],
    )?;
    let json = repo.dir.join("run.json");
    let output = repo.run(
        &[
            "run",
            "ci",
            "--jobs",
            "2",
            "--continue",
            "--json",
            &json.to_string_lossy(),
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(
        stdout.contains("needs step ready, which failed"),
        "{stdout}"
    );
    assert!(!stdout.contains("deploy | "), "{stdout}");

    let document: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
    let steps = document["steps"].as_array().ok_or("no steps")?;
    let states: Vec<&str> = steps.iter().filter_map(|s| s["state"].as_str()).collect();
    assert_eq!(states, ["success", "failure", "failure", "skipped"]);
    assert_eq!(steps[3]["reason"], "blocked");
    assert_eq!(steps[3]["by"], "ready");
    assert_eq!(steps[3]["by_kind"], "step");
    let deploy = document["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == "packages/a#deploy"))
        .ok_or("no deploy task")?;
    assert_eq!(deploy["state"], "skipped");
    assert_eq!(deploy["skipped"]["reason"], "blocked_by_step");
    assert_eq!(deploy["skipped"]["step"], "ready");
    Ok(())
}

#[test]
fn a_workflow_of_strings_has_no_steps_in_its_document() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.plain]\nsteps = [\"build\"]\n",
        fx("out:build")
    );
    let repo = RunRepo::new("steps-plain", &contract, &["a"])?;
    let json = repo.dir.join("run.json");
    let output = repo.run(&["run", "plain", "--json", &json.to_string_lossy()], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let document: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
    assert!(document.get("steps").is_none(), "{document}");
    Ok(())
}
