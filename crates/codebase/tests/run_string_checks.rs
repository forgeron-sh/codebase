//! MIS-0060 J3: a workflow written as a list of strings is published as checks, and only when
//! asked. With `--report-md` it gets a table of one check per string step, named
//! `<workflow> / <step text>`, whose state comes from the tasks that string selects (DEC-0057,
//! DEC-0059); with `--checks github` one check run per string step
//! (`run_checks_github.rs`). Without either flag its
//! standard output, standard error and run JSON are byte for byte those of the binary before
//! MIS-0060: stored goldens of that binary's output (`tests/expect/run/strings-*`), so that the
//! test does not compare the new binary with itself (NB-0102 N7).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// `fmt`, `lint` and `test` of one project, `lint` failing; the workflow `check` lists them as
/// strings.
fn contract() -> String {
    format!(
        "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.lint]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.check]\nsteps = [\"fmt\", \"lint\", \"test\"]\n",
        fx("out:fmt"),
        fx("out:lint,exit:3"),
        fx("out:test"),
    )
}

/// `--no-cache`: the expected outputs are those of a run without the task cache (MIS-0061).
const ARGS: [&str; 6] = ["run", "check", "--no-cache", "--jobs", "1", "--continue"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join("tests/expect/run").join(name))?.replace("\r\n", "\n"))
}

/// The durations of a text masked, as `run_cli.rs` and `run_json.rs` mask them, and the
/// directory of the repository.
fn masked(text: &str, repo: &RunRepo) -> Result<String, Box<dyn Error>> {
    let text = text
        .replace("\r\n", "\n")
        .replace(&repo.root.to_string_lossy().into_owned(), "<root>");
    let text = Regex::new(r"[0-9]+\.[0-9]+?s")?.replace_all(&text, "<d>");
    let text = Regex::new(r#""(duration_ms|waited_ms)": \d+"#)?.replace_all(&text, r#""$1": 0"#);
    Ok(text.into_owned())
}

fn run(repo: &RunRepo, args: &[&str], env: &[(&str, &str)]) -> Result<Output, Box<dyn Error>> {
    let mut command = repo.command(args, env);
    for name in [
        "GITHUB_TOKEN",
        "GITHUB_REPOSITORY",
        "GITHUB_SHA",
        "GITHUB_EVENT_NAME",
        "GITHUB_EVENT_PATH",
        "GITHUB_API_URL",
        "GITHUB_ACTIONS",
        "GITHUB_STEP_SUMMARY",
        "CODEBASE_TEST_LOOPBACK",
    ] {
        command.env_remove(name);
    }
    Ok(command.output()?)
}

#[test]
fn without_the_flags_the_output_and_the_json_are_those_of_before() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = RunRepo::new("strings-before", &contract(), &["a"])?;
    let json = repo.root.join("run.json");
    let mut args = ARGS.to_vec();
    let json_arg = json.to_string_lossy().into_owned();
    args.extend(["--json", json_arg.as_str()]);
    let output = run(&repo, &args, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(
        masked(&out(&output), &repo)?,
        golden("strings-check.stdout.txt")?
    );
    assert_eq!(
        masked(&err(&output), &repo)?,
        golden("strings-check.stderr.txt")?
    );
    let document = fs::read_to_string(&json)?;
    assert_eq!(masked(&document, &repo)?, golden("strings-check.json")?);
    let value: Value = serde_json::from_str(&document)?;
    assert!(value.get("steps").is_none(), "no `steps` in the run JSON");
    Ok(())
}

#[test]
fn report_md_writes_one_check_per_string_step() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = RunRepo::new("strings-md", &contract(), &["a"])?;
    let file = repo.root.join("summary.md");
    let path = file.to_string_lossy().into_owned();
    let mut args = ARGS.to_vec();
    args.extend(["--report-md", path.as_str()]);
    let output = run(&repo, &args, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = masked(&fs::read_to_string(&file)?, &repo)?;
    assert_eq!(text, golden("strings-check.md")?);
    // The terminal is that of a run without the flag.
    assert_eq!(
        masked(&out(&output), &repo)?,
        golden("strings-check.stdout.txt")?
    );
    assert_eq!(
        masked(&err(&output), &repo)?,
        golden("strings-check.stderr.txt")?
    );
    Ok(())
}

#[test]
fn a_task_selected_by_two_strings_belongs_to_both_checks() -> Test {
    if !has_git() {
        return Ok(());
    }
    let text = contract().replace(
        "steps = [\"fmt\", \"lint\", \"test\"]",
        "steps = [\"lint\", \"packages/a#lint\", \"fmt\"]",
    );
    let repo = RunRepo::new("strings-twice", &text, &["a"])?;
    let file = repo.root.join("twice.md");
    let path = file.to_string_lossy().into_owned();
    let output = run(
        &repo,
        &[
            "run",
            "check",
            "--no-cache",
            "--jobs",
            "1",
            "--continue",
            "--report-md",
            &path,
        ],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = fs::read_to_string(&file)?;
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("| ✓ ") || l.starts_with("| ✗ "))
        .collect();
    assert_eq!(rows.len(), 3, "{text}");
    assert!(rows[0].starts_with("| ✗ | lint | failure |"), "{text}");
    assert!(
        rows[1].starts_with("| ✗ | packages/a#lint | failure |"),
        "{text}"
    );
    assert!(rows[2].starts_with("| ✓ | fmt | success |"), "{text}");
    Ok(())
}

/// MIS-0062 K2 (NB-0114 N6): in a run of graph and string workflows, the rows of the Markdown
/// and the check runs follow the order of the plan's targets, not the graph steps first.
#[test]
fn a_mixed_run_lists_its_workflows_in_the_order_of_the_targets() -> Test {
    if !has_git() {
        return Ok(());
    }
    let text = format!(
        "{}\n[workflows.graph]\nsteps = [\n  {{ id = \"build\", targets = [\"fmt\"] }},\n  {{ id = \"after\", targets = [\"test\"], needs = [\"build\"] }},\n]\n",
        contract().replace("exit:3", "out:lint")
    );
    let repo = RunRepo::new("strings-order", &text, &["a"])?;
    let headings = |first: &str, second: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let file = repo.root.join(format!("{first}-{second}.md"));
        let path = file.to_string_lossy().into_owned();
        let output = run(
            &repo,
            &[
                "run",
                first,
                second,
                "--no-cache",
                "--jobs",
                "1",
                "--report-md",
                path.as_str(),
            ],
            &[],
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        Ok(fs::read_to_string(&file)?
            .lines()
            .filter(|line| line.starts_with("### "))
            .map(str::to_owned)
            .collect())
    };
    assert_eq!(headings("check", "graph")?, ["### check", "### graph"]);
    assert_eq!(headings("graph", "check")?, ["### graph", "### check"]);
    Ok(())
}
