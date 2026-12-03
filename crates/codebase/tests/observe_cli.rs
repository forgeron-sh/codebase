//! Milestone J2 acceptance check (MIS-0042): `codebase run --observe` reports the files a task
//! wrote outside its declared outputs, and never gates.
//!
//! (a) a task that writes into `src/` is reported (`tests/expect/observe/*.txt`), and the run
//! exits 0, or 1 when the task fails, as without `--observe`; (b) writes into the declared
//! outputs (`dist/**`, a `/out/x` root pattern) and into an ignored directory have no line;
//! (d) for exits 0, 1, 2, 4 and 130 (Unix), the exit code and the summary lines are those of a
//! run without `--observe`, and observe that cannot work (not a git work tree, a report path
//! that cannot be written) says so on one line and changes nothing else; (e) `--observe --jobs
//! 4` and `--observe-report` alone are usage errors, with nothing started; (f) the report
//! validates against `schema/codebase-observe-1.json`, equals its golden with `stats` masked,
//! and the schema file is the generated one. (c) is in `observe_links`; (g) is every existing
//! test of `run`, `broker` and `run_workflow`, unchanged.

#[path = "support/run_fixture.rs"]
mod run_fixture;

#[path = "support/observe_fixture.rs"]
mod observe_fixture;

use std::error::Error;
use std::fs;

use observe_fixture::{expected, ox, report, root, summary_and_observe, summary_only};
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    observe_fixture::act_as_tool();
}

/// The line that says the tasks run one at a time.
const ONE_AT_A_TIME: &str = "codebase: --observe runs one task at a time\n";

fn generator(run: &str) -> String {
    format!(
        "schema = 1\n\n[tasks.gen]\nfor = \"*\"\nrun = '''{}'''\noutputs = [\"dist/**\"]\n",
        ox(
            "mk:src/generated.rs,append:src/lib.rs,mk:dist/bundle.js",
            run
        )
    )
}

fn repo_with_sources(label: &str, contract: &str) -> Result<RunRepo, Box<dyn Error>> {
    let repo = RunRepo::new(label, contract, &["a"])?;
    repo.write("packages/a/src/lib.rs", "// lib\n")?;
    Ok(repo)
}

#[test]
fn a_write_into_src_is_reported_and_the_run_exits_0() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo_with_sources("src", &generator(""))?;
    let output = repo.run(&["run", "--observe", "gen"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert_eq!(summary_and_observe(&stdout)?, expected("write.stdout.txt")?);
    assert!(stderr.contains(ONE_AT_A_TIME), "{stderr}");
    assert!(!stderr.contains("codebase: observe:"), "{stderr}");
    Ok(())
}

#[test]
fn a_failed_task_is_reported_too_and_the_run_exits_1() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo_with_sources("fails", &generator("exit:1"))?;
    let output = repo.run(&["run", "--observe", "gen"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert_eq!(
        summary_and_observe(&stdout)?,
        expected("write-fails.stdout.txt")?
    );
    Ok(())
}

#[test]
fn writes_into_the_outputs_and_ignored_directories_have_no_line() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\noutputs = [\"dist/**\", \"/out/x\"]\n",
        ox(
            "mk:dist/a.js,mk:dist/deep/b.js,mk:../../out/x/report.txt,mk:cache/c.bin,mk:../../ignored/d.txt",
            ""
        )
    );
    let repo = RunRepo::new("outputs", &contract, &["a"])?;
    repo.write(".gitignore", "packages/a/cache/\nignored/\n")?;
    let output = repo.run(&["run", "--observe", "build"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert_eq!(
        summary_and_observe(&stdout)?,
        "ok          packages/a#build  1 attempt  <duration>\n\
         1 task: 1 ok, 0 flaky, 0 failed, 0 timed out, 0 skipped, 0 interrupted\n\
         observe: 1 task observed, 0 wrote outside their outputs (0 files)\n"
    );
    Ok(())
}

/// The exit code and the summary lines of `args`, with and without `--observe`.
fn same_with_and_without(
    repo: &RunRepo,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<(i32, String, String), Box<dyn Error>> {
    let plain = repo.run(args, env)?;
    let mut observed_args = vec!["run", "--observe"];
    observed_args.extend(args.iter().skip(1));
    let observed = repo.run(&observed_args, env)?;
    assert_eq!(
        code(&plain),
        code(&observed),
        "{}{}\n---\n{}{}",
        out(&plain),
        err(&plain),
        out(&observed),
        err(&observed)
    );
    assert_eq!(summary_only(&out(&plain))?, summary_only(&out(&observed))?);
    Ok((code(&observed), out(&observed), err(&observed)))
}

#[test]
fn the_exit_codes_and_the_summary_are_those_without_observe() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.ok]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.fails]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.missing]\nfor = \"*\"\nrun = \"no-such-program-of-codebase --version\"\n",
        ox("mk:src/ok.txt", "out:ok"),
        ox("mk:src/fails.txt", "exit:1"),
    );
    let repo = RunRepo::new("codes", &contract, &["a"])?;
    for (target, expected_code) in [("ok", 0), ("fails", 1), ("missing", 4)] {
        let (exit, stdout, stderr) = same_with_and_without(&repo, &["run", target], &[])?;
        assert_eq!(exit, expected_code, "{target}: {stdout}{stderr}");
    }
    // 2: a contract that this version refuses stops the run before any task, as without.
    let loose = RunRepo::new(
        "codes2",
        &format!(
            "schema = 1\n\n[env]\nmode = \"loose\"\n\n[tasks.ok]\nfor = \"*\"\nrun = '''{}'''\n",
            fx("out:ok")
        ),
        &["a"],
    )?;
    let (exit, stdout, stderr) = same_with_and_without(&loose, &["run", "ok"], &[])?;
    assert_eq!(exit, 2, "{stdout}{stderr}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_interrupted_run_exits_130_with_and_without_observe() -> Test {
    use std::time::Duration;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.slow]\nfor = \"*\"\nrun = '''{}'''\n",
        ox("mk:src/slow.txt", "pid:fx.pid,sleep:30000")
    );
    let mut summaries = Vec::new();
    for args in [
        vec!["run", "slow", "--jobs", "1"],
        vec!["run", "--observe", "slow"],
    ] {
        let repo = RunRepo::new("int", &contract, &["a"])?;
        let pid_file = repo.project_file("a", "fx.pid");
        let mut guard = run_fixture::Guard::new(vec![pid_file.clone()]);
        guard.spawn(&mut repo.command(&args, &[]))?;
        run_fixture::pid_in(&pid_file, Duration::from_secs(30)).ok_or("the task did not start")?;
        let pid = i32::try_from(guard.pid().ok_or("no codebase")?)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .ok_or("no pid")?;
        rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
        let output = guard.finish(Duration::from_secs(60))?;
        assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
        summaries.push(summary_only(&out(&output))?);
        assert_eq!(guard.remaining(), Vec::<u32>::new());
    }
    assert_eq!(summaries.first(), summaries.get(1));
    Ok(())
}

#[test]
fn not_a_git_work_tree_is_one_line_and_changes_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo_with_sources("bare", &generator(""))?;
    // A work tree git cannot reach: git still reads the index (the model of `codebase run`,
    // which needs no work tree), and cannot list the working tree (observe).
    let missing = repo.root.join("no-work-tree");
    let missing = missing.to_string_lossy().into_owned();
    let bare = [("GIT_WORK_TREE", missing.as_str())];
    let (exit, stdout, stderr) = same_with_and_without(&repo, &["run", "gen"], &bare)?;
    assert_eq!(exit, 0, "{stdout}{stderr}");
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: observe:"))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(
        lines
            .first()
            .is_some_and(|line| line.contains("cannot list")),
        "{stderr}"
    );
    // The report says so, and no task is observed.
    let path = repo.root.join("bare.json");
    let path_text = path.to_string_lossy().into_owned();
    let output = repo.run(
        &["run", "--observe", "--observe-report", &path_text, "gen"],
        &bare,
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let value = report(&path)?;
    assert_eq!(value["status"], "unavailable");
    assert!(value["reason"].as_str().is_some_and(|r| !r.is_empty()));
    assert_eq!(value["tasks"][0]["observed"], false);
    Ok(())
}

#[test]
fn a_report_that_cannot_be_written_is_one_line_and_changes_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo_with_sources("unwritable", &generator(""))?;
    let output = repo.run(
        &[
            "run",
            "--observe",
            "--observe-report",
            "no/such/directory/report.json",
            "gen",
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("codebase: observe:"))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(
        lines
            .first()
            .is_some_and(|line| line.contains("no/such/directory/report.json")),
        "{stderr}"
    );
    assert_eq!(summary_and_observe(&stdout)?, expected("write.stdout.txt")?);
    Ok(())
}

#[test]
fn usage_errors_start_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo_with_sources("usage", &generator(""))?;
    for args in [
        vec!["run", "--observe", "--jobs", "4", "gen"],
        vec!["run", "--observe-report", "r.json", "gen"],
    ] {
        let output = repo.run(&args, &[])?;
        assert_eq!(code(&output), 2, "{args:?}: {}", err(&output));
        assert!(
            !repo.project_file("a", "src/generated.rs").exists(),
            "{args:?} started a task"
        );
        assert!(!repo.dir.join("r.json").exists());
    }
    // One job is what --observe runs anyway.
    let output = repo.run(&["run", "--observe", "--jobs", "1", "gen"], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(())
}

#[test]
fn the_report_validates_and_equals_its_golden() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.gen]\nfor = \"*\"\nrun = '''{}'''\noutputs = [\"dist/**\", \"{{a,b}}/**\"]\n\n\
         [tasks.clean]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"gen\"]\n\n\
         [tasks.never]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"clean\"]\n\n\
         [workflows.all]\nsteps = [\"codebase:check\", \"never\"]\n",
        ox("mk:src/generated.rs,mk:dist/bundle.js", ""),
        ox("rm:src/lib.rs", "exit:1"),
        ox("mk:src/never.rs", ""),
    );
    let repo = repo_with_sources("golden", &contract)?;
    // In the repository: the report file itself is not a write of any task.
    let output = repo.run(
        &[
            "run",
            "--observe",
            "--continue",
            "--observe-report",
            "observe.json",
            "all",
        ],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    let value = report(&repo.dir.join("observe.json"))?;
    let golden: serde_json::Value = serde_json::from_str(&expected("report.json")?)?;
    assert_eq!(value, golden, "{value:#}");
    assert_eq!(
        summary_and_observe(&stdout)?,
        expected("report.stdout.txt")?
    );
    Ok(())
}

#[test]
fn the_schema_file_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-observe-1.json"))?;
    assert_eq!(
        committed.replace("\r\n", "\n"),
        codebase_observe::json_schema(),
        "schema/codebase-observe-1.json is out of date: regenerate it with \
         `cargo run -p codebase-observe --example generate-observe-schema > schema/codebase-observe-1.json`"
    );
    Ok(())
}
