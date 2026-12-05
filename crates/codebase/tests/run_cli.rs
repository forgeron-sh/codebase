//! Milestone J3 acceptance check (MIS-0026), the command: `codebase run` prints each line of a
//! task with its prefix (stdout to stdout, stderr to stderr, control characters escaped, an
//! unfinished last line completed), announces every retry, and ends with a summary; the outputs
//! equal `tests/expect/run/*.txt` with the durations masked. Exit codes: 0 every task succeeded
//! (a flaky one too), 1 a failure or a plan error, 2 a usage error or an invalid contract, 4 a
//! command that is not on the PATH. (130 is checked by `run_signals`.)

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::Path;

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// A file of `tests/expect/run/`, with LF line ends.
fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/expect/run")
            .join(name),
    )?
    .replace("\r\n", "\n"))
}

/// The output with the duration that ends each line of the summary masked.
fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    let duration = Regex::new(r"(?m)  \d+\.\ds$")?;
    Ok(duration.replace_all(text, "  <duration>").into_owned())
}

/// The lines of `text` written by Codebase itself or with `prefix`.
fn lines_of(text: &str, prefixes: &[&str]) -> String {
    text.lines()
        .filter(|line| prefixes.iter().any(|p| line.starts_with(p)))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn the_output_has_prefixes_escapes_and_a_summary() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.hello]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.after]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"hello\"]\n",
        fx("out:hello world,err:to stderr,control,partial:no end of line"),
        fx("out:second")
    );
    let repo = RunRepo::new("output", &contract, &["a"])?;
    // `--no-cache`: the goldens are those of a run without the task cache (MIS-0061).
    let output = repo.run(&["run", "after", "--jobs", "1", "--no-cache"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert_eq!(masked(&out(&output))?, expected("output.stdout.txt")?);
    assert_eq!(
        lines_of(&err(&output), &["packages/", "codebase:"]),
        expected("output.stderr.txt")?
    );
    Ok(())
}

#[test]
fn failures_retries_and_skips_are_in_the_summary() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n\
         [tasks.broken]\nfor = \"*\"\nrun = '''{}'''\n\n\
         [tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\nretries = 2\n\n\
         [tasks.slow]\nfor = \"*\"\nrun = '''{}'''\ntimeout = \"200ms\"\n\n\
         [tasks.blocked]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"broken\"]\n\n\
         [tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("exit:3"),
        fx("fail-once:failed.txt,out:passed"),
        fx("sleep:30000"),
        fx("write:blocked.txt"),
        fx("out:fine"),
    );
    let repo = RunRepo::new("failures", &contract, &["a"])?;
    let output = repo.run(
        &[
            "run",
            "--no-cache",
            "broken",
            "flaky",
            "slow",
            "blocked",
            "fine",
            "--continue",
            "--jobs",
            "1",
            "--kill-grace",
            "1s",
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert_eq!(
        masked(&lines_of(
            &stdout,
            &[
                "ok",
                "flaky",
                "failed",
                "timed out",
                "skipped",
                "interrupted",
                "5 tasks"
            ]
        ))?,
        expected("failures.summary.txt")?
    );
    assert_eq!(
        lines_of(&stderr, &["codebase:"]),
        expected("failures.stderr.txt")?
    );
    assert!(!repo.project_file("a", "blocked.txt").exists());
    Ok(())
}

#[test]
fn exit_codes() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.ok]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.fails]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\nretries = 1\n\n[tasks.missing]\nfor = \"*\"\nrun = \"no-such-program-of-codebase --version\"\n",
        fx("out:ok"),
        fx("exit:1"),
        fx("fail-once:failed.txt")
    );
    let repo = RunRepo::new("codes", &contract, &["a", "b"])?;
    let run = |args: &[&str]| repo.run(args, &[]);

    let ok = run(&["run", "ok"])?;
    assert_eq!(code(&ok), 0, "{}", err(&ok));
    assert!(out(&ok).contains("2 tasks: 2 ok,"), "{}", out(&ok));

    // A flaky task: the run succeeds, the summary and the retry line say so.
    let flaky = run(&["run", "packages/a#flaky"])?;
    assert_eq!(code(&flaky), 0, "{}", err(&flaky));
    assert!(out(&flaky).contains("1 flaky"), "{}", out(&flaky));
    assert!(
        err(&flaky).contains("codebase: packages/a#flaky: attempt 2 of 2 (attempt 1: exit 1)"),
        "{}",
        err(&flaky)
    );

    let fails = run(&["run", "fails"])?;
    assert_eq!(code(&fails), 1, "{}", err(&fails));

    // A plan error: the message and the exit code of `codebase plan`, nothing run.
    let plan = run(&["run", "nothing-is-called-this"])?;
    assert_eq!(code(&plan), 1);
    assert!(err(&plan).contains("CBK-0522"), "{}", err(&plan));
    assert!(out(&plan).is_empty(), "{}", out(&plan));

    // Usage errors.
    for args in [
        &["run", "ok", "--continue", "--fail-fast"][..],
        &["run", "ok", "--jobs", "0"],
        &["run", "ok", "--kill-grace", "soon"],
        &["run"],
    ] {
        let usage = run(args)?;
        assert_eq!(code(&usage), 2, "{args:?}: {}", err(&usage));
    }

    // A command that is not on the PATH of the task: nothing starts.
    let missing = run(&["run", "ok", "missing"])?;
    assert_eq!(code(&missing), 4, "{}", err(&missing));
    assert!(err(&missing).contains("CBK-0533"), "{}", err(&missing));
    assert!(err(&missing).contains("no-such-program-of-codebase"));
    assert!(!out(&missing).contains("packages/a#ok | ok"));

    // An invalid contract.
    repo.write("codebase.toml", "schema = 1\n[tasks.x]\nunknown = 1\n")?;
    let invalid = run(&["run", "x"])?;
    assert_eq!(code(&invalid), 2, "{}", err(&invalid));
    Ok(())
}

#[test]
fn a_chain_stops_at_its_first_failure_and_environment_words_reach_their_command() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.chain]\nfor = \"*\"\nrun = '''{} && {} && {}'''\n",
        fx("out:one"),
        fx("out:two,exit:5"),
        fx("write:third.txt")
    );
    let repo = RunRepo::new("chain", &contract, &["a"])?;
    let output = repo.run(&["run", "chain"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert!(stdout.contains("packages/a#chain | one"), "{stdout}");
    assert!(stdout.contains("packages/a#chain | two"), "{stdout}");
    assert!(stdout.contains("1 attempt: exit 5"), "{stdout}");
    assert!(!repo.project_file("a", "third.txt").exists());
    Ok(())
}
