//! Milestone J3 acceptance check (MIS-0027): one `codebase run` honours the slots of the
//! classes and its scheduler stays live while a task waits.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`). A slot is held by
//! another process either by the test itself, through the broker, or by another task of the
//! same run. The order is read from files and from the order of the lines of Codebase's
//! standard error, never from durations. Every process a test starts is killed when it ends.

#[path = "support/live.rs"]
mod live;
#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use codebase_broker::{ClassName, Holder, Slot, Taken, try_take};
use live::{Live, masked};
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Generous: a loaded runner is slow to start processes.
const START: Duration = Duration::from_secs(60);
const EXIT: Duration = Duration::from_secs(120);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn expected(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(
        fs::read_to_string(repo_root().join("tests/expect/broker").join(name))?
            .replace("\r\n", "\n"),
    )
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn wait_for(path: &Path) -> Test {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > START {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// Holds slot 0 of `class` in `home` from this test process, as another run would.
fn hold(home: &Path, class: &str) -> Result<Slot, Box<dyn std::error::Error>> {
    let class = ClassName::new(class).map_err(|e| e.to_string())?;
    let holder = Holder {
        pid: std::process::id(),
        worktree: "tester".to_owned(),
        task: "test-holder".to_owned(),
        started: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    };
    match try_take(home, &class, 1, &holder)? {
        Taken::Held(slot) => Ok(slot),
        Taken::Busy(_) => Err("the slot is not free".into()),
    }
}

/// The lines of the summary and the waiting message, as the expected files hold them.
fn lines_with<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.lines().filter(|line| line.contains(needle)).collect()
}

#[test]
fn with_max_concurrent_2_three_tasks_of_a_class_never_run_more_than_two_at_once() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let marks_dir = tempdir("pool")?;
    let marks = shown(&marks_dir.0);
    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"pool\" }}\n",
        fx(&format!("enter:2:-:{marks},sleep:1500,leave:-:{marks}"))
    );
    let repo = RunRepo::new("pool", &contract, &["a", "b", "c"])?;
    fs::write(
        repo.home.join("config.toml"),
        "[resources.class.pool]\nmax_concurrent = 2\n",
    )?;
    let output = repo.run(&["run", "heavy", "--jobs", "3"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let log = fs::read_to_string(marks_dir.0.join("log"))?;
    let counts: Vec<usize> = log
        .lines()
        .filter(|line| line.starts_with("enter "))
        .filter_map(|line| line.rsplit(' ').next()?.parse().ok())
        .collect();
    assert_eq!(counts.len(), 3, "{log}");
    assert!(counts.iter().all(|count| *count <= 2), "{log}");
    // Two did run at once: the limit is 2, not 1.
    assert!(counts.contains(&2), "{log}");
    assert!(
        err(&output).contains("waiting for slot pool (held by pid "),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn a_waiting_task_does_not_hold_its_cpu_slots_and_says_whom_it_waits_for() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // One slot of `--jobs`: `a#heavy` comes first and waits for its class, which this test
    // holds; `b#free`, of no class, runs meanwhile, and only then is the class released.
    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"path:packages/a\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n\n[tasks.free]\nfor = \"path:packages/b\"\nrun = '''{}'''\n",
        fx("write:heavy-ran"),
        fx("write:free-ran")
    );
    let repo = RunRepo::new("cpus", &contract, &["a", "b"])?;
    let slot = hold(&repo.home, "heavy")?;
    let mut run = Live::spawn(&mut repo.command(&["run", "heavy", "free", "--jobs", "1"], &[]))?;
    run.wait_stderr("waiting for slot heavy", START)?;
    wait_for(&repo.project_file("b", "free-ran"))?;
    assert!(!repo.project_file("a", "heavy-ran").exists());
    drop(slot);
    let status = run.finish(EXIT)?;
    assert!(status.success(), "{}{}", run.stdout(), run.stderr());
    assert!(repo.project_file("a", "heavy-ran").exists());
    let said = masked(&lines_with(&run.stderr(), "waiting for slot").join("\n"))?;
    assert_eq!(format!("{said}\n"), expected("waiting.txt")?);
    // The summary, without the lines the tasks printed.
    let summary: String = run
        .stdout()
        .lines()
        .filter(|line| !line.contains(" | ") && !line.ends_with(" |"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(masked(&summary)?, expected("summary.txt")?);
    Ok(())
}

#[test]
fn a_waiting_tasks_timeout_starts_when_it_runs() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\ntimeout = \"3s\"\n",
        fx("sleep:100")
    );
    let repo = RunRepo::new("timeout", &contract, &["a"])?;
    let slot = hold(&repo.home, "heavy")?;
    let mut run = Live::spawn(&mut repo.command(&["run", "heavy"], &[]))?;
    run.wait_stderr("waiting for slot heavy", START)?;
    // Held longer than the timeout.
    std::thread::sleep(Duration::from_millis(4_500));
    drop(slot);
    let status = run.finish(EXIT)?;
    assert!(status.success(), "{}{}", run.stdout(), run.stderr());
    assert!(
        run.stdout()
            .contains("ok          packages/a#heavy  1 attempt, waited "),
        "{}",
        run.stdout()
    );
    Ok(())
}

#[test]
fn a_retry_keeps_the_slot_between_its_attempts() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // `a#heavy` cannot be started (its program, a path, is not there): it is retried after
    // 100, 200 and 400 ms, and keeps its slot through the pauses, so `b#heavy`, which asks
    // every 200 ms, runs only once `a#heavy` has failed for good.
    let contract = format!(
        "schema = 1\n\n[tasks.flaky]\nfor = \"path:packages/a\"\nrun = './missing-tool'\nretries = 3\nresources = {{ class = \"heavy\" }}\n\n[tasks.after]\nfor = \"path:packages/b\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n",
        fx("err:b-ran")
    );
    let repo = RunRepo::new("retry", &contract, &["a", "b"])?;
    let output = repo.run(&["run", "flaky", "after", "--jobs", "2", "--continue"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 1, "{}{stderr}", out(&output));
    let waiting = stderr
        .find("codebase: packages/b#after: waiting for slot heavy (held by pid ")
        .ok_or_else(|| format!("no waiting message: {stderr}"))?;
    let last_attempt = stderr
        .find("packages/a#flaky: attempt 4 of 4")
        .ok_or_else(|| format!("no fourth attempt: {stderr}"))?;
    let ran = stderr
        .find("packages/b#after | b-ran")
        .ok_or_else(|| format!("b did not run: {stderr}"))?;
    assert!(waiting < last_attempt && last_attempt < ran, "{stderr}");
    assert!(
        stderr.contains("task packages/a#flaky, "),
        "the waiter does not name the holder: {stderr}"
    );
    assert!(
        out(&output).contains("ok          packages/b#after  1 attempt, waited "),
        "{}",
        out(&output)
    );
    Ok(())
}

#[test]
fn a_failed_or_timed_out_task_releases_its_slot() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, first, extra) in [
        ("fail", "sleep:300,exit:3", ""),
        ("time", "sleep:60000", "timeout = \"1s\"\n"),
    ] {
        let contract = format!(
            "schema = 1\n\n[tasks.first]\nfor = \"path:packages/a\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n{extra}\n[tasks.second]\nfor = \"path:packages/b\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n",
            fx(first),
            fx("write:second-ran")
        );
        let repo = RunRepo::new(label, &contract, &["a", "b"])?;
        let output = repo.run(
            &[
                "run",
                "first",
                "second",
                "--jobs",
                "2",
                "--continue",
                "--kill-grace",
                "500ms",
            ],
            &[],
        )?;
        assert_eq!(
            code(&output),
            1,
            "{label}: {}{}",
            out(&output),
            err(&output)
        );
        assert!(
            err(&output).contains("packages/b#second: waiting for slot heavy"),
            "{label}: {}",
            err(&output)
        );
        assert!(
            out(&output).contains("ok          packages/b#second  1 attempt, waited "),
            "{label}: {}",
            out(&output)
        );
        assert!(repo.project_file("b", "second-ran").exists(), "{label}");
    }
    Ok(())
}

#[test]
fn fail_fast_stops_a_waiting_task() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.hold]\nfor = \"path:packages/a\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n\n[tasks.wait]\nfor = \"path:packages/b\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n\n[tasks.bad]\nfor = \"path:packages/c\"\nrun = '''{}'''\n",
        fx("pid:fx.pid,sleep:60000"),
        fx("write:wait-ran"),
        fx("sleep:1500,exit:3")
    );
    let repo = RunRepo::new("failfast", &contract, &["a", "b", "c"])?;
    let _tasks = run_fixture::Guard::new(vec![repo.project_file("a", "fx.pid")]);
    let output = repo.run(
        &[
            "run",
            "hold",
            "wait",
            "bad",
            "--jobs",
            "3",
            "--fail-fast",
            "--kill-grace",
            "500ms",
        ],
        &[],
    )?;
    let summary = out(&output);
    assert_eq!(code(&output), 1, "{summary}{}", err(&output));
    assert!(
        err(&output).contains("packages/b#wait: waiting for slot heavy"),
        "{}",
        err(&output)
    );
    assert!(
        summary.contains(
            "skipped     packages/b#wait  not started: packages/c#bad failed while waiting for slot heavy"
        ),
        "{summary}"
    );
    assert!(summary.contains("interrupted packages/a#hold"), "{summary}");
    assert!(summary.contains("failed      packages/c#bad"), "{summary}");
    assert!(!repo.project_file("b", "wait-ran").exists());
    Ok(())
}

#[test]
fn a_configuration_error_or_a_bad_class_name_exits_2_with_nothing_started() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n",
        fx("write:ran")
    );
    let repo = RunRepo::new("config", &contract, &["a"])?;
    fs::write(
        repo.home.join("config.toml"),
        "[resources.class.heavy]\nmax_concurrent = 0\n",
    )?;
    let output = repo.run(&["run", "heavy"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{}{stderr}", out(&output));
    assert!(stderr.contains("CBK-0537"), "{stderr}");
    assert!(stderr.contains("config.toml"), "{stderr}");
    assert!(
        stderr.contains("resources.class.heavy.max_concurrent"),
        "{stderr}"
    );
    assert!(stderr.contains("line 2"), "{stderr}");
    assert!(!repo.project_file("a", "ran").exists());

    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"../x\" }}\n",
        fx("write:ran")
    );
    let repo = RunRepo::new("class", &contract, &["a"])?;
    let output = repo.run(&["run", "heavy"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{}{stderr}", out(&output));
    assert!(stderr.contains("CBK-0536"), "{stderr}");
    assert!(stderr.contains("packages/a#heavy"), "{stderr}");
    assert!(!repo.project_file("a", "ran").exists());
    assert!(!repo.home.join("locks").exists());
    Ok(())
}

#[test]
fn a_run_with_no_class_does_not_read_the_configuration() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.plain]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("write:ran")
    );
    let repo = RunRepo::new("noclass", &contract, &["a"])?;
    fs::write(repo.home.join("config.toml"), "not toml at all\n")?;
    let output = repo.run(&["run", "plain"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert!(repo.project_file("a", "ran").exists());
    assert!(!repo.home.join("locks").exists());
    Ok(())
}

/// A directory removed at the end.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn tempdir(label: &str) -> Result<TempDir, Box<dyn std::error::Error>> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cbm-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(TempDir(dir))
}

/// A FIFO planted at the holder file of a held slot: the run still waits, says it does not
/// know the holder, and Ctrl-C ends it (review B1: it used to block in `open` for ever).
#[cfg(unix)]
#[test]
fn a_fifo_at_the_holder_file_does_not_block_the_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n",
        fx("write:ran")
    );
    let repo = RunRepo::new("fifo", &contract, &["a"])?;
    let slot = hold(&repo.home, "heavy")?;
    let holder_file = repo.home.join("locks/slots/heavy.0.holder");
    fs::remove_file(&holder_file)?;
    let made = std::process::Command::new("mkfifo")
        .arg(&holder_file)
        .status()
        .is_ok_and(|s| s.success());
    if !made {
        eprintln!("skipped: mkfifo is not available");
        return Ok(());
    }
    let mut run = Live::spawn(&mut repo.command(&["run", "heavy"], &[]))?;
    run.wait_stderr("waiting for slot heavy (held by another process)", START)?;
    let pid = i32::try_from(run.pid())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    let status = run.finish(EXIT)?;
    assert_eq!(status.code(), Some(130), "{}{}", run.stdout(), run.stderr());
    assert!(!repo.project_file("a", "ran").exists());
    drop(slot);
    Ok(())
}
