//! Milestone J2 acceptance check (MIS-0033): `codebase run <workflow>` runs the tasks of the
//! steps of the workflow, each once, as one graph, with the summary, the prefixes and the exit
//! codes of `codebase run`; `--continue` and `--fail-fast` act as for tasks; the built-in step
//! `codebase:check` runs this binary's own `codebase check` at the root of the repository,
//! with the environment and the PATH that `codebase run` received (orchestrator decision,
//! 2026-11-30, over W3's "strict environment": under the strict PATH, Windows has no `git`).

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
    // On every system, Windows included, where the strict PATH has no `git`.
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
    // What `codebase check` says, with the prefix of the task.
    assert!(
        format!("{stdout}{stderr}").contains("codebase:check | ")
            && format!("{stdout}{stderr}").contains("readme"),
        "{stdout}{stderr}"
    );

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

/// The `git` the PATH of the test finds, when there is one.
#[cfg(unix)]
fn path_git() -> Option<std::path::PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
}

/// `codebase:check` runs with the environment and the PATH that `codebase run` received, as a
/// `codebase check` typed in its place would. A `git` shim placed first on the PATH, in the
/// test's own directory, logs the process that started it (`$PPID`) and the canary variable
/// `CBWF_CANARY`, which the strict allowlist drops, then runs the real `git`. A line with a
/// parent other than `codebase run` itself, carrying the canary, is the child `codebase check`.
/// Before the orchestrator decision of 2026-11-30 the child had the strict PATH and never ran
/// the shim.
#[cfg(unix)]
#[test]
fn codebase_check_runs_with_the_environment_of_codebase_run() -> Test {
    use std::os::unix::fs::PermissionsExt;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let Some(real) = path_git() else {
        eprintln!("skipped: no git on the PATH of the test");
        return Ok(());
    };
    let repo = RunRepo::new(
        "inherited-check",
        &contract("\n[workflows.check]\nsteps = [\"codebase:check\"]\n"),
        &["a"],
    )?;
    let shims = repo.root.join("shims");
    std::fs::create_dir_all(&shims)?;
    let log = repo.root.join("git.log");
    let shim = shims.join("git");
    std::fs::write(
        &shim,
        format!(
            "#!/bin/sh\necho \"$PPID $CBWF_CANARY\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    )?;
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755))?;
    let path = format!(
        "{}:{}",
        shims.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let child = repo
        .command(
            &["run", "check", "--jobs", "1"],
            &[("PATH", &path), ("CBWF_CANARY", "seen")],
        )
        .spawn()?;
    let run_pid = child.id().to_string();
    let output = child.wait_with_output()?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert_eq!(
        summary_line(&stdout, "codebase:check").as_deref(),
        Some("ok"),
        "{stdout}"
    );
    let lines = std::fs::read_to_string(&log)?;
    assert!(
        lines.lines().any(|line| line == format!("{run_pid} seen")),
        "codebase run itself ran the shim: {lines}"
    );
    assert!(
        lines
            .lines()
            .any(|line| !line.starts_with(&format!("{run_pid} ")) && line.ends_with(" seen")),
        "codebase check did not run the shim with the canary: {lines}"
    );
    Ok(())
}
