//! Milestone J2 acceptance check (MIS-0033): `codebase run <workflow>` runs the tasks of the
//! steps of the workflow, each once, as one graph, with the summary, the prefixes and the exit
//! codes of `codebase run`; `--continue` and `--fail-fast` act as for tasks; the built-in step
//! `codebase:check` runs this binary's own `codebase check` at the root of the repository,
//! under the strict environment of the run.
//!
//! The strict environment gives a task the system directories of `exec --strict` as its PATH
//! (`/usr/bin`, `/bin`; Windows: `%SystemRoot%\System32`). `codebase check` needs `git`, which
//! is there on Linux and macOS and not on Windows: there `codebase:check` fails, saying that
//! `git` is not on its PATH, and these tests check that it does (`docs/run.md`).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::time::{Duration, Instant};

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// A contract of two tasks, `hello` and `after` (which needs `hello`), and `more`.
fn contract(more: &str) -> String {
    format!(
        "schema = 1\n\n[tasks.hello]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.after]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"hello\"]\n{more}",
        fx("out:hello"),
        fx("out:after"),
    )
}

/// How many lines of `text` are `line`.
fn count(text: &str, line: &str) -> usize {
    text.lines().filter(|l| *l == line).count()
}

/// The line of the summary of `task`, its duration dropped.
fn summary_line(stdout: &str, task: &str) -> Option<String> {
    stdout
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some(task))
        .map(|line| line.split_whitespace().next().unwrap_or("").to_owned())
}

/// The message of `codebase check` when it finds no `git` (Windows, under the strict PATH).
const NO_GIT: &str = "`git` is not installed or not on the PATH";

#[test]
fn a_workflow_runs_each_of_its_tasks_once_and_codebase_check() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new(
        "workflow",
        &contract(
            "\n[workflows.check]\nsteps = [\"codebase:check\", \"after\", \"packages/a#hello\", \"hello\"]\n",
        ),
        &["a", "b"],
    )?;
    let output = repo.run(&["run", "check", "--jobs", "1"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    for task in [
        "packages/a#hello",
        "packages/b#hello",
        "packages/a#after",
        "packages/b#after",
    ] {
        let word = task.rsplit('#').next().unwrap_or_default();
        assert_eq!(
            count(&stdout, &format!("{task} | {word}")),
            1,
            "{task}: {stdout}{stderr}"
        );
        assert_eq!(
            summary_line(&stdout, task).as_deref(),
            Some("ok"),
            "{stdout}"
        );
    }
    if cfg!(windows) {
        assert_eq!(code(&output), 1, "{stdout}{stderr}");
        assert_eq!(
            summary_line(&stdout, "codebase:check").as_deref(),
            Some("failed"),
            "{stdout}"
        );
        assert!(
            stderr.contains("codebase:check | ") && stderr.contains(NO_GIT),
            "{stderr}"
        );
    } else {
        assert_eq!(code(&output), 0, "{stdout}{stderr}");
        assert_eq!(
            summary_line(&stdout, "codebase:check").as_deref(),
            Some("ok"),
            "{stdout}"
        );
        assert!(
            stdout.contains("5 tasks: 5 ok, 0 flaky, 0 failed"),
            "{stdout}"
        );
    }
    // The workflow ran nothing of its own in the repository.
    assert!(!repo.dir.join("codebase:check").exists());
    Ok(())
}

/// A repository whose contract check fails: `codebase:check` fails, and the run with it, with
/// the exit codes and the summary of any failed task; without `--continue` nothing else starts
/// after it (it comes first: it has no project).
#[test]
fn a_failing_codebase_check_fails_the_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new(
        "failing-check",
        &contract(
            "\n[[rule]]\nid = \"readme\"\nfor = \"*\"\nrequires = [\"README.md\"]\n\n[workflows.check]\nsteps = [\"codebase:check\", \"hello\"]\n",
        ),
        &["a"],
    )?;
    let output = repo.run(&["run", "check", "--jobs", "1"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert_eq!(
        summary_line(&stdout, "codebase:check").as_deref(),
        Some("failed"),
        "{stdout}"
    );
    assert_eq!(
        summary_line(&stdout, "packages/a#hello").as_deref(),
        Some("skipped"),
        "{stdout}"
    );
    assert!(
        stderr.contains("codebase: codebase:check: failed: exit "),
        "{stderr}"
    );
    if !cfg!(windows) {
        // What `codebase check` says, with the prefix of the task.
        assert!(
            format!("{stdout}{stderr}").contains("codebase:check | ")
                && format!("{stdout}{stderr}").contains("readme"),
            "{stdout}{stderr}"
        );
    }

    let output = repo.run(&["run", "check", "--jobs", "1", "--continue"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert_eq!(
        summary_line(&stdout, "packages/a#hello").as_deref(),
        Some("ok"),
        "{stdout}"
    );
    Ok(())
}

/// A failing step fails the run; `--continue` and `--fail-fast` act on the tasks of a workflow
/// as on any tasks.
#[test]
fn continue_and_fail_fast_act_on_the_tasks_of_a_workflow() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let more = format!(
        "\n[tasks.broken]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.slow]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.stop]\nsteps = [\"broken\", \"fine\"]\n\n[workflows.fast]\nsteps = [\"broken\", \"slow\"]\n",
        fx("exit:3"),
        fx("out:fine"),
        fx("sleep:30000"),
    );
    let repo = RunRepo::new("continue", &contract(&more), &["a"])?;

    // By default no new task starts after a failure.
    let output = repo.run(&["run", "stop", "--jobs", "1"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert_eq!(
        summary_line(&stdout, "packages/a#broken").as_deref(),
        Some("failed")
    );
    assert_eq!(
        summary_line(&stdout, "packages/a#fine").as_deref(),
        Some("skipped"),
        "{stdout}"
    );

    // `--continue`: every task that does not depend on the failure still runs.
    let output = repo.run(&["run", "stop", "--jobs", "1", "--continue"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert_eq!(
        summary_line(&stdout, "packages/a#fine").as_deref(),
        Some("ok"),
        "{stdout}"
    );

    // `--fail-fast`: the running tasks are terminated and reported `interrupted`.
    let start = Instant::now();
    let output = repo.run(
        &[
            "run",
            "fast",
            "--jobs",
            "2",
            "--fail-fast",
            "--kill-grace",
            "1s",
        ],
        &[],
    )?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert!(start.elapsed() < Duration::from_secs(25), "{stdout}");
    assert_eq!(
        summary_line(&stdout, "packages/a#slow").as_deref(),
        Some("interrupted"),
        "{stdout}"
    );
    Ok(())
}

/// The real `git` the strict PATH of a task finds on this system, when there is one.
#[cfg(unix)]
fn strict_git() -> Option<&'static str> {
    ["/usr/bin/git", "/bin/git"]
        .into_iter()
        .find(|path| std::path::Path::new(path).is_file())
}

/// `codebase:check` runs under the strict environment of the run: a `git` placed first on the
/// PATH of `codebase run` is not the one it runs. The decoy, in the test's own directory, runs
/// the real `git` for `codebase run` itself (which has `CBWF_PARENT` in its environment) and
/// writes `leaked` otherwise: under a PATH or an environment that is not the strict one,
/// `codebase check` would reach it.
#[cfg(unix)]
#[test]
fn codebase_check_runs_under_the_strict_environment() -> Test {
    use std::os::unix::fs::PermissionsExt;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let Some(real) = strict_git() else {
        eprintln!("skipped: no git in the system directories of the strict PATH");
        return Ok(());
    };
    let repo = RunRepo::new(
        "strict-check",
        &contract("\n[workflows.check]\nsteps = [\"codebase:check\"]\n"),
        &["a"],
    )?;
    let decoys = repo.root.join("decoys");
    std::fs::create_dir_all(&decoys)?;
    let leaked = repo.root.join("leaked");
    let decoy = decoys.join("git");
    std::fs::write(
        &decoy,
        format!(
            "#!/bin/sh\nif [ -n \"$CBWF_PARENT\" ]; then exec '{real}' \"$@\"; fi\necho leaked > '{}'\nexit 97\n",
            leaked.display()
        ),
    )?;
    std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o755))?;
    let path = format!(
        "{}:{}",
        decoys.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = repo.run(
        &["run", "check", "--jobs", "1"],
        &[("PATH", &path), ("CBWF_PARENT", "1")],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert_eq!(
        summary_line(&stdout, "codebase:check").as_deref(),
        Some("ok"),
        "{stdout}"
    );
    assert!(!leaked.exists(), "the decoy git was run: {stdout}{stderr}");
    Ok(())
}
