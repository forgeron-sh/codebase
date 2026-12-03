//! Milestone J3 acceptance check (MIS-0042): observe is bounded on a large repository.
//!
//! `a_large_repository_stays_within_the_bounds` is `#[ignore]` (it is slow to set up) and runs
//! in its own step of `ci.yml` with `--run-ignored only`: a repository of 100 000 tracked files
//! in 1 000 directories, plus an ignored `target/` of 20 000 files. One task writes 3 files into
//! a source directory and 100 into `target/`: exactly the 3 are reported, `stats.entries`
//! counts no ignored file, the snapshots and the diff stay within 20 s on Linux, 40 s on macOS
//! and 120 s on Windows (a debug build), and on Linux the peak resident memory is at most
//! 128 MiB. Then, on Unix, a `SIGINT` sent while the snapshot after a task is taken ends the
//! run with 130 within 2 s, the next task never started.
//!
//! `a_lowered_hard_limit_gives_too_large` lowers the limit with the test-only setting
//! (`docs/observe.md`): `too_large`, one line, and the exit code unchanged.

#[path = "support/run_fixture.rs"]
mod run_fixture;

#[path = "support/observe_fixture.rs"]
mod observe_fixture;

use std::fs;
use std::path::Path;
use std::time::Instant;

use observe_fixture::{commit_all, ox, report};
use run_fixture::{RunRepo, Test, code, err, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    observe_fixture::act_as_tool();
}

const FILES: usize = 100_000;
const DIRECTORIES: usize = 1_000;
const IGNORED: usize = 20_000;

/// The bound on both snapshots and the diff of one task, by system.
fn time_bound_ms() -> u64 {
    if cfg!(windows) {
        120_000
    } else if cfg!(target_os = "macos") {
        40_000
    } else {
        20_000
    }
}

const PEAK_RSS_BOUND: u64 = 128 * 1024 * 1024;

/// The 100 000 files, committed, and the ignored `target/`.
fn large(repo: &RunRepo) -> Test {
    let per_directory = FILES / DIRECTORIES;
    for d in 0..DIRECTORIES {
        let dir = repo.dir.join(format!("tree/d{d:04}"));
        fs::create_dir_all(&dir)?;
        for f in 0..per_directory {
            fs::write(dir.join(format!("f{f:03}.txt")), "x\n")?;
        }
    }
    let target = repo.dir.join("target/debug");
    fs::create_dir_all(&target)?;
    for n in 0..IGNORED {
        fs::write(target.join(format!("o{n:05}.o")), "o\n")?;
    }
    fs::create_dir_all(repo.dir.join("packages/a/src"))?;
    fs::write(repo.dir.join("packages/a/src/lib.rs"), "// lib\n")?;
    fs::write(repo.dir.join(".gitignore"), "/target/\n")?;
    commit_all(&repo.dir)?;
    Ok(())
}

fn writes_of(value: &serde_json::Value) -> Vec<String> {
    value
        .pointer("/tasks/0/writes")
        .and_then(serde_json::Value::as_array)
        .map(|writes| {
            writes
                .iter()
                .filter_map(|w| w["path"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
#[ignore = "slow to set up: 100 000 files; run by ci.yml with --run-ignored only"]
fn a_large_repository_stays_within_the_bounds() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let target_writes: Vec<String> = (0..100)
        .map(|n| format!("mk:../../target/debug/new{n:03}.o"))
        .collect();
    let actions = format!(
        "mk:src/one.rs,mk:src/two.rs,mk:src/three.rs,{}",
        target_writes.join(",")
    );
    let contract = format!(
        "schema = 1\n\n[tasks.write]\nfor = \"*\"\nrun = '''{}'''\n\n\
         [tasks.mark]\nfor = \"*\"\nrun = '''{}'''\n\n\
         [tasks.after]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"mark\"]\n",
        ox(&actions, ""),
        ox("", "pid:mark.pid"),
        ox("mk:src/after.rs", "pid:after.pid,sleep:30000"),
    );
    let repo = RunRepo::new("size", &contract, &["a"])?;
    let setup = Instant::now();
    large(&repo)?;
    eprintln!("setup: {} ms", setup.elapsed().as_millis());

    let path = repo.root.join("size.json");
    let path_text = path.to_string_lossy().into_owned();
    let output = repo.run(
        &["run", "--observe", "--observe-report", &path_text, "write"],
        &[],
    )?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    eprintln!("stats: {}", raw["stats"]);
    let value = report(&path)?;
    assert_eq!(value["status"], "complete");
    assert_eq!(
        writes_of(&value),
        [
            "packages/a/src/one.rs",
            "packages/a/src/three.rs",
            "packages/a/src/two.rs"
        ]
    );
    let entries = raw["stats"]["entries"].as_u64().ok_or("no entries")?;
    // The tracked files, the few files of the fixture, and not one ignored file.
    assert!(
        (FILES as u64..FILES as u64 + 20).contains(&entries),
        "{entries} entries"
    );
    let snapshot_ms = raw["stats"]["snapshot_ms"]
        .as_u64()
        .ok_or("no snapshot_ms")?;
    let diff_ms = raw["stats"]["diff_ms"].as_u64().ok_or("no diff_ms")?;
    assert!(
        snapshot_ms + diff_ms <= time_bound_ms(),
        "{snapshot_ms} ms + {diff_ms} ms"
    );
    if cfg!(target_os = "linux") {
        let peak = raw["stats"]["peak_rss_bytes"]
            .as_u64()
            .ok_or("no peak_rss_bytes on Linux")?;
        assert!(peak <= PEAK_RSS_BOUND, "peak {peak} bytes");
    } else {
        assert!(raw["stats"]["peak_rss_bytes"].is_null());
    }
    interrupted_during_a_snapshot(&repo)?;
    Ok(())
}

/// Unix: a `SIGINT` sent once the first task has exited, while the snapshot after it is taken,
/// ends the run with 130 within 2 s; the task that needs it never starts.
#[cfg(unix)]
fn interrupted_during_a_snapshot(repo: &RunRepo) -> Test {
    use std::time::Duration;
    let mark_pid = repo.project_file("a", "mark.pid");
    let after_pid = repo.project_file("a", "after.pid");
    let path = repo.root.join("interrupted.json");
    let path_text = path.to_string_lossy().into_owned();
    let mut guard = run_fixture::Guard::new(vec![mark_pid.clone(), after_pid.clone()]);
    guard.spawn(&mut repo.command(
        &["run", "--observe", "--observe-report", &path_text, "after"],
        &[],
    ))?;
    let task = run_fixture::pid_in(&mark_pid, Duration::from_secs(120))
        .ok_or("the first task did not start")?;
    if !run_fixture::gone(task, Duration::from_secs(60)) {
        return Err("the first task did not end".into());
    }
    let pid = i32::try_from(guard.pid().ok_or("no codebase")?)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    let signalled = Instant::now();
    let output = guard.finish(Duration::from_secs(60))?;
    let elapsed = signalled.elapsed();
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    assert!(
        elapsed <= Duration::from_secs(2),
        "{elapsed:?} after the SIGINT"
    );
    assert!(!Path::new(&after_pid).exists(), "the next task started");
    let value = report(&path)?;
    assert_eq!(
        value.pointer("/status").and_then(serde_json::Value::as_str),
        Some("interrupted")
    );
    assert_eq!(
        value
            .pointer("/tasks/0/observed")
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[cfg(not(unix))]
fn interrupted_during_a_snapshot(_repo: &RunRepo) -> Test {
    Ok(())
}

#[test]
fn a_lowered_hard_limit_gives_too_large() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.write]\nfor = \"*\"\nrun = '''{}'''\n",
        ox("mk:src/one.rs", "exit:1")
    );
    let repo = RunRepo::new("limit", &contract, &["a"])?;
    for n in 0..30 {
        repo.write(&format!("tree/f{n:02}.txt"), "x\n")?;
    }
    let path = repo.root.join("limit.json");
    let path_text = path.to_string_lossy().into_owned();
    let plain = repo.run(&["run", "write"], &[])?;
    for (name, value) in [
        ("CODEBASE_OBSERVE_TEST_MAX_ENTRIES", "10"),
        ("CODEBASE_OBSERVE_TEST_MAX_PATH_BYTES", "100"),
    ] {
        let output = repo.run(
            &["run", "--observe", "--observe-report", &path_text, "write"],
            &[(name, value)],
        )?;
        let stderr = err(&output);
        assert_eq!(code(&output), code(&plain), "{name}: {stderr}");
        assert_eq!(code(&output), 1, "{name}: {stderr}");
        let lines: Vec<&str> = stderr
            .lines()
            .filter(|line| line.starts_with("codebase: observe:"))
            .collect();
        assert_eq!(lines.len(), 1, "{name}: {stderr}");
        assert!(
            lines.first().is_some_and(|line| line.contains("limit")),
            "{name}: {stderr}"
        );
        let report = report(&path)?;
        assert_eq!(report["status"], "too_large", "{name}");
        assert_eq!(report["tasks"][0]["observed"], false, "{name}");
        let limit = if name.ends_with("ENTRIES") {
            &report["limits"]["max_entries"]
        } else {
            &report["limits"]["max_path_bytes"]
        };
        assert_eq!(limit.as_u64(), value.parse().ok(), "{name}");
    }
    Ok(())
}
