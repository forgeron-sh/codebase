//! Milestone J4 acceptance check (MIS-0050), the modes of a run: a gate holds back the step
//! after it whatever the mode (`--observe` runs one task at a time, in an order that respects
//! the barriers), and `--affected` leaves a step with no affected task skipped, counting as
//! passed (DEC-0057).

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

fn position(text: &str, needle: &str) -> Result<usize, Box<dyn Error>> {
    text.find(needle)
        .ok_or_else(|| format!("`{needle}` is not in:\n{text}").into())
}

#[test]
fn a_step_after_a_gate_runs_after_the_steps_before_it_in_every_mode() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.after]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"fmt\", targets = [\"fmt\"] }},\n  {{ id = \"test\", targets = [\"test\"] }},\n  {{ id = \"done\", targets = [], needs = [\"fmt\", \"test\"] }},\n  {{ id = \"after\", targets = [\"after\"], needs = [\"done\"] }},\n]\n",
        fx("sleep:200,write:fmt.mark,out:fmt"),
        fx("write:test.mark,out:test"),
        fx("out:after"),
    );
    let repo = RunRepo::new("steps-marks", &contract, &["a"])?;
    for extra in [&["--jobs", "4"][..], &["--observe"][..]] {
        let mut args = vec!["run", "ci"];
        args.extend(extra);
        let output = repo.run(&args, &[])?;
        let (stdout, stderr) = (out(&output), err(&output));
        assert_eq!(code(&output), 0, "{stdout}{stderr}");
        assert!(stdout.contains("3 tasks: 3 ok"), "{stdout}");
        let after = position(&stdout, "#after | ")?;
        assert!(position(&stdout, "#fmt | ")? < after, "{stdout}");
        assert!(position(&stdout, "#test | ")? < after, "{stdout}");
    }
    assert!(repo.project_file("a", "fmt.mark").exists());
    assert!(repo.project_file("a", "test.mark").exists());
    Ok(())
}

#[test]
fn a_step_with_no_affected_task_counts_as_passed_in_a_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\ninputs = [\"src/**\"]\nrun = '''{}'''\n\n[tasks.deploy]\nfor = \"*\"\ninputs = [\"src/**\"]\nrun = '''{}'''\n\n[workflows.ci]\nsteps = [\n  {{ id = \"left\", targets = [\"packages/a#build\"] }},\n  {{ id = \"right\", targets = [\"packages/b#build\"] }},\n  {{ id = \"ready\", targets = [], needs = [\"left\", \"right\"] }},\n  {{ id = \"ship\", targets = [\"packages/a#deploy\"], needs = [\"ready\"] }},\n]\n",
        fx("out:build"),
        fx("out:deploy"),
    );
    let repo = RunRepo::new("steps-affected", &contract, &["a", "b"])?;
    repo.write("packages/a/src/changed.txt", "changed\n")?;
    let json = repo.dir.join("run.json");
    let output = repo.run(
        &[
            "run",
            "ci",
            "--affected",
            "--base",
            "HEAD",
            "--json",
            &json.to_string_lossy(),
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(!stdout.contains("packages/b#build | "), "{stdout}");
    assert!(stdout.contains("packages/a#deploy | deploy"), "{stdout}");
    let document: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
    let steps = document["steps"].as_array().ok_or("no steps")?;
    let states: Vec<(&str, Option<&str>)> = steps
        .iter()
        .filter_map(|s| Some((s["state"].as_str()?, s["reason"].as_str())))
        .collect();
    assert_eq!(
        states,
        [
            ("success", None),
            ("skipped", Some("not_affected")),
            ("success", None),
            ("success", None),
        ]
    );
    Ok(())
}
