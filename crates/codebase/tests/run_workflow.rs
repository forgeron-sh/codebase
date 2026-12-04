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

/// The canary of [`the_other_tasks_of_a_workflow_keep_the_strict_environment`]: no allowlist
/// lets it through.
const STRICT_CANARY: &str = "CBWF_STRICT_CANARY";

/// On Unix, a `git` shim first on a PATH, in the test's own directory, that logs the process
/// that started it and [`STRICT_CANARY`], then runs the real `git`: the PATH to give the run
/// and the log. `None` without a `git` on the PATH of the test, or on another system.
#[cfg(unix)]
fn canary_shim(
    repo: &run_fixture::RunRepo,
) -> Result<Option<(String, std::path::PathBuf)>, Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;

    let Some(real) = path_git() else {
        return Ok(None);
    };
    let shims = repo.root.join("canary-shims");
    std::fs::create_dir_all(&shims)?;
    let log = repo.root.join("canary.log");
    let shim = shims.join("git");
    std::fs::write(
        &shim,
        format!(
            "#!/bin/sh\necho \"$PPID ${STRICT_CANARY}\" >> '{}'\nexec '{}' \"$@\"\n",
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
    Ok(Some((path, log)))
}

#[cfg(not(unix))]
fn canary_shim(
    _repo: &run_fixture::RunRepo,
) -> Result<Option<(String, std::path::PathBuf)>, Box<dyn std::error::Error>> {
    Ok(None)
}

/// MIS-0035 K2: in a workflow that holds `codebase:check`, only `codebase:check` runs with the
/// environment `codebase run` received; the other tasks keep the strict one, at `--jobs 1` and
/// `--jobs 4`. The tasks print the names of their variables: a canary set in the environment
/// of the run is not among them. On Unix the `git` shim of [`canary_shim`] shows that the same
/// canary reached `codebase check`, the child of `codebase run` that ran `git` with it. Run
/// against a `codebase run` that gave every task the environment it received, the test fails
/// (MIS-0035 report).
#[test]
fn the_other_tasks_of_a_workflow_keep_the_strict_environment() -> Test {
    strict_environment_of("strict-others", "[\"codebase:check\", \"show\"]")
}

/// The same canary for a task of a step written as a table, behind a barrier (MIS-0050 J4): the
/// environment of a task of a step is that of a task outside a workflow.
#[test]
fn a_task_of_a_step_with_needs_keeps_the_strict_environment() -> Test {
    strict_environment_of(
        "strict-steps",
        "[\"codebase:check\", { id = \"show\", targets = [\"show\"], needs = [\"codebase:check\"] }]",
    )
}

fn strict_environment_of(label: &str, steps: &str) -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new(
        label,
        &contract(&format!(
            "\n[tasks.show]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.check]\nsteps = {steps}\n",
            fx("env")
        )),
        &["a", "b"],
    )?;
    let shim = canary_shim(&repo)?;
    for jobs in ["1", "4"] {
        if let Some((_, log)) = &shim {
            std::fs::remove_file(log).ok();
        }
        let mut env = vec![(STRICT_CANARY, "seen")];
        if let Some((path, _)) = &shim {
            env.push(("PATH", path.as_str()));
        }
        let child = repo
            .command(&["run", "check", "--jobs", jobs], &env)
            .spawn()?;
        let run_pid = child.id().to_string();
        let output = child.wait_with_output()?;
        let (stdout, stderr) = (out(&output), err(&output));
        // What a failure shows: the tasks print the values of their variables, which are not
        // repeated in the test's output.
        let shown: String = stdout
            .lines()
            .filter(|line| !line.contains(" | var "))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(code(&output), 0, "--jobs {jobs}: {shown}{stderr}");
        assert_eq!(
            summary_line(&stdout, "codebase:check").as_deref(),
            Some("ok"),
            "--jobs {jobs}: {shown}"
        );
        for project in ["a", "b"] {
            let prefix = format!("packages/{project}#show | ");
            let names = stdout
                .lines()
                .find_map(|line| line.strip_prefix(&prefix)?.strip_prefix("env="))
                .ok_or_else(|| format!("--jobs {jobs}: no variables of {prefix}: {shown}"))?;
            assert!(
                !names
                    .split(',')
                    .any(|name| name.eq_ignore_ascii_case(STRICT_CANARY)),
                "--jobs {jobs}: the task {prefix}inherited {STRICT_CANARY}"
            );
        }
        assert!(
            !stdout
                .lines()
                .any(|line| line.starts_with("packages/") && line.contains(STRICT_CANARY)),
            "--jobs {jobs}: a task printed {STRICT_CANARY}"
        );
        if let Some((_, log)) = &shim {
            let lines = std::fs::read_to_string(log)?;
            assert!(
                lines.lines().any(
                    |line| !line.starts_with(&format!("{run_pid} ")) && line.ends_with(" seen")
                ),
                "--jobs {jobs}: codebase check did not run git with the canary: {lines}"
            );
        }
    }
    Ok(())
}

/// `--continue` and `--fail-fast` with steps that need each other (MIS-0050 J4): by default
/// nothing starts after the failure; with `--continue` what does not wait for the failed step
/// runs and what does is skipped, naming the step; with `--fail-fast` the running task is
/// terminated and the gate behind it never runs.
#[test]
fn continue_and_fail_fast_act_on_the_tasks_of_steps() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let more = format!(
        "\n[tasks.broken]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.last]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.slow]\nfor = \"*\"\nrun = '''{}'''\n\n[workflows.stop]\nsteps = [\n  {{ id = \"b\", targets = [\"broken\"] }},\n  {{ id = \"f\", targets = [\"fine\"] }},\n  {{ id = \"l\", targets = [\"last\"], needs = [\"b\"] }},\n]\n\n[workflows.fast]\nsteps = [\n  {{ id = \"b\", targets = [\"broken\"] }},\n  {{ id = \"s\", targets = [\"slow\"] }},\n  {{ id = \"ready\", targets = [], needs = [\"b\", \"s\"] }},\n  {{ id = \"l\", targets = [\"last\"], needs = [\"ready\"] }},\n]\n",
        fx("exit:3"),
        fx("out:fine"),
        fx("out:last"),
        fx("sleep:30000"),
    );
    let repo = RunRepo::new("steps-continue", &contract(&more), &["a"])?;

    let output = repo.run(&["run", "stop", "--jobs", "1"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert_eq!(
        summary_line(&stdout, "packages/a#fine").as_deref(),
        Some("skipped"),
        "{stdout}"
    );
    assert_eq!(
        summary_line(&stdout, "packages/a#last").as_deref(),
        Some("skipped"),
        "{stdout}"
    );

    let output = repo.run(&["run", "stop", "--jobs", "1", "--continue"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "{stdout}{}", err(&output));
    assert_eq!(
        summary_line(&stdout, "packages/a#fine").as_deref(),
        Some("ok"),
        "{stdout}"
    );
    assert!(
        stdout.contains("needs step b, which failed"),
        "the skip does not name the step: {stdout}"
    );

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
    assert!(
        !stdout.contains("packages/a#last | "),
        "the step behind the gate ran: {stdout}"
    );
    Ok(())
}
