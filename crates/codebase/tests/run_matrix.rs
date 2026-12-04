//! Milestone J4 acceptance check (MIS-0051): `codebase run <workflow>` runs the instances of a
//! step with a `matrix` and skips those whose `when` is false or whose platform is not the
//! run's, as the plan says (DEC-0058):
//!
//! - a literal axis runs each task instance once, each seeing `CODEBASE_MATRIX_<AXIS>` and no
//!   other `CODEBASE_MATRIX_*`, whatever the parent or a `NAME=value` word sets;
//! - a false `when` is skipped with the reason `when`, counts as passed, and the steps that
//!   need it run;
//! - `when = "affected"` under `--affected --base` skips the step that is not affected;
//! - an instance for another platform is skipped with the reason `platform`;
//! - a failing task instance is exit 1 and a gate over its step is `failure`;
//! - the run JSON validates against `schema/codebase-run-1.json`.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn validate(document: &Value) -> Test {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(document)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    Ok(())
}

/// Runs `args` in `repo` with a JSON report; the stdout, the exit code and the document.
fn run_json(
    repo: &RunRepo,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<(String, i32, Value), Box<dyn Error>> {
    let json = repo.dir.join("run.json");
    let path = json.to_string_lossy().into_owned();
    let mut all: Vec<&str> = args.to_vec();
    all.extend_from_slice(&["--json", &path]);
    let output = repo.run(&all, env)?;
    let stdout = format!("{}{}", out(&output), err(&output));
    let document: Value =
        serde_json::from_str(&fs::read_to_string(&json)?).map_err(|e| format!("{e}: {stdout}"))?;
    validate(&document)?;
    Ok((stdout, code(&output), document))
}

fn step<'a>(document: &'a Value, id: &str) -> Result<&'a Value, Box<dyn Error>> {
    document["steps"]
        .as_array()
        .and_then(|steps| steps.iter().find(|s| s["id"] == id))
        .ok_or_else(|| format!("no step `{id}` in {document}").into())
}

#[test]
fn a_literal_axis_runs_each_task_instance_once_with_its_own_variable() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // `plain` is no instance: it must see no `CODEBASE_MATRIX_*` at all. `word` sets the
    // variable itself in a `NAME=value` word: the matrix value wins.
    let contract = format!(
        "schema = 1\n\n[tasks.plain]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.word]\nfor = \"*\"\nrun = '''CODEBASE_MATRIX_TARGET=word {}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"plain\", targets = [\"plain\"] }},\n  {{ id = \"unit\", targets = [\"test\", \"word\"], matrix = {{ target = [\"x86\", \"arm\"] }} }},\n  {{ id = \"done\", targets = [], needs = [\"unit\"] }},\n]\n",
        fx("env"),
        fx("env"),
        fx("env"),
    );
    let repo = RunRepo::new("matrix-literal", &contract, &["a"])?;
    let (stdout, exit, document) = run_json(
        &repo,
        &["run", "ci", "--jobs", "4"],
        // A canary in Codebase's own environment: it reaches no task.
        &[("CODEBASE_MATRIX_EVIL", "evil")],
    )?;
    assert_eq!(exit, 0, "{stdout}");
    assert!(!stdout.contains("CODEBASE_MATRIX_EVIL"), "{stdout}");
    assert!(!stdout.contains("evil"), "{stdout}");
    let ids: Vec<&str> = document["tasks"]
        .as_array()
        .ok_or("no tasks")?
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    for id in [
        "packages/a#plain",
        "packages/a#test[target=arm]",
        "packages/a#test[target=x86]",
        "packages/a#word[target=arm]",
        "packages/a#word[target=x86]",
    ] {
        assert!(ids.contains(&id), "{id} is not in {ids:?}");
    }
    assert_eq!(ids.len(), 5, "{ids:?}");
    // Each instance sees its own value, once, and no other `CODEBASE_MATRIX_*`.
    for value in ["x86", "arm"] {
        assert_eq!(
            stdout
                .matches(&format!("var CODEBASE_MATRIX_TARGET={value}"))
                .count(),
            2,
            "test and word see `{value}`: {stdout}"
        );
    }
    assert!(!stdout.contains("CODEBASE_MATRIX_TARGET=word"), "{stdout}");
    assert_eq!(
        stdout.matches("var CODEBASE_MATRIX_").count(),
        4,
        "{stdout}"
    );
    // The step that is no instance sees none of them.
    let plain = stdout
        .lines()
        .find(|line| line.contains("#plain | env="))
        .ok_or_else(|| format!("no env line of plain: {stdout}"))?;
    assert!(!plain.contains("CODEBASE_MATRIX_"), "{plain}");
    assert_eq!(step(&document, "unit (x86)")?["state"], "success");
    assert_eq!(step(&document, "done")?["state"], "success");
    Ok(())
}

#[test]
fn a_false_when_is_skipped_with_its_reason_and_counts_as_passed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"lint\", targets = [\"lint\"], when = \"git.branch == 'nope'\" }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"lint\"] }},\n  {{ id = \"done\", targets = [], needs = [\"lint\", \"test\"] }},\n]\n",
        fx("out:lint"),
        fx("out:test"),
    );
    let repo = RunRepo::new("matrix-when", &contract, &["a", "b"])?;
    let (stdout, exit, document) = run_json(&repo, &["run", "ci"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    let lint = step(&document, "lint")?;
    assert_eq!(lint["state"], "skipped", "{lint}");
    assert_eq!(lint["reason"], "when", "{lint}");
    assert_eq!(step(&document, "test")?["state"], "success");
    assert_eq!(step(&document, "done")?["state"], "success");
    assert!(!stdout.contains("#lint | "), "{stdout}");
    assert!(stdout.contains("#test | test"), "{stdout}");
    // The tasks of the skipped step are not in the plan, so not in the run.
    let tasks = document["tasks"].as_array().ok_or("no tasks")?;
    assert!(tasks.iter().all(|t| t["task"] != "lint"), "{tasks:?}");
    Ok(())
}

#[test]
fn a_true_when_runs_the_step() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let branch = Command::new("git").args(["--version"]).output()?;
    assert!(branch.status.success());
    let contract = format!(
        "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [{{ id = \"lint\", targets = [\"lint\"], when = \"git.branch == 'main' && !ci || ci\" }}]\n",
        fx("out:lint"),
    );
    let repo = RunRepo::new("matrix-when-true", &contract, &["a"])?;
    let (stdout, exit, document) = run_json(&repo, &["run", "ci"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    assert_eq!(step(&document, "lint")?["state"], "success", "{stdout}");
    Ok(())
}

#[test]
fn when_affected_skips_the_step_the_change_does_not_reach() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"**\"]\n\n[workflows.ci]\nsteps = [\n  {{ id = \"ta\", targets = [\"packages/a#test\"], when = \"affected\" }},\n  {{ id = \"tb\", targets = [\"packages/b#test\"], when = \"affected\" }},\n]\n",
        fx("out:test"),
    );
    let repo = RunRepo::new("matrix-affected", &contract, &["a", "b"])?;
    repo.write("packages/b/changed.txt", "changed\n")?;
    for args in [&["add", "-A"][..], &["commit", "-q", "-m", "change b"][..]] {
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(&repo.dir)
            .output()?;
        assert!(output.status.success(), "{}", err(&output));
    }
    let (stdout, exit, document) =
        run_json(&repo, &["run", "ci", "--affected", "--base", "HEAD~1"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    let ta = step(&document, "ta")?;
    assert_eq!(ta["state"], "skipped", "{ta}");
    assert_eq!(ta["reason"], "when", "{ta}");
    assert_eq!(step(&document, "tb")?["state"], "success", "{stdout}");
    // Without `--affected` every task counts as affected: both run.
    let (stdout, exit, document) = run_json(&repo, &["run", "ci"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    assert_eq!(step(&document, "ta")?["state"], "success", "{stdout}");
    Ok(())
}

#[test]
fn an_instance_for_another_platform_is_skipped_as_passed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"build\", targets = [\"build\"], matrix = {{ platform = [\"linux-x64-gnu\", \"darwin-arm64\"] }} }},\n  {{ id = \"test\", targets = [\"test\"], needs = [\"build\"] }},\n]\n",
        fx("out:build"),
        fx("out:test"),
    );
    let repo = RunRepo::new("matrix-platform", &contract, &["a"])?;
    let (stdout, exit, document) =
        run_json(&repo, &["run", "ci", "--platform", "linux-x64-gnu"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    assert_eq!(
        step(&document, "build (linux-x64-gnu)")?["state"],
        "success"
    );
    let other = step(&document, "build (darwin-arm64)")?;
    assert_eq!(other["state"], "skipped", "{other}");
    assert_eq!(other["reason"], "platform", "{other}");
    assert_eq!(step(&document, "test")?["state"], "success");
    assert_eq!(stdout.matches("#build | build").count(), 1, "{stdout}");
    // The other platform, the other way round.
    let (stdout, exit, document) =
        run_json(&repo, &["run", "ci", "--platform", "darwin-arm64"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    assert_eq!(
        step(&document, "build (linux-x64-gnu)")?["reason"],
        "platform"
    );
    assert_eq!(step(&document, "build (darwin-arm64)")?["state"], "success");
    Ok(())
}

#[test]
fn a_failing_task_instance_is_exit_1_and_the_gate_over_it_fails() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"unit\", targets = [\"test\"], matrix = {{ target = [\"x86\", \"arm\"] }} }},\n  {{ id = \"done\", targets = [], needs = [\"unit\"] }},\n]\n",
        fx("exit:3"),
    );
    let repo = RunRepo::new("matrix-failing", &contract, &["a"])?;
    let (stdout, exit, document) = run_json(&repo, &["run", "ci", "--continue"], &[])?;
    assert_eq!(exit, 1, "{stdout}");
    assert_eq!(step(&document, "unit (x86)")?["state"], "failure");
    assert_eq!(step(&document, "unit (arm)")?["state"], "failure");
    assert_eq!(step(&document, "done")?["state"], "failure");
    assert_eq!(
        document["tasks"]
            .as_array()
            .map(|tasks| tasks.iter().filter(|t| t["state"] == "failed").count()),
        Some(2)
    );
    Ok(())
}

#[test]
fn a_workflow_without_a_matrix_or_a_when_has_the_same_document_as_before() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\"test\"]\n",
        fx("out:test"),
    );
    let repo = RunRepo::new("matrix-none", &contract, &["a"])?;
    // No platform is needed: an unknown machine would still run it.
    let (stdout, exit, document) = run_json(&repo, &["run", "ci"], &[])?;
    assert_eq!(exit, 0, "{stdout}");
    assert!(document.get("steps").is_none(), "{document}");
    let text = document.to_string();
    for key in ["matrix", "when", "platform"] {
        assert!(!text.contains(&format!("\"{key}\"")), "{key}: {text}");
    }
    Ok(())
}
