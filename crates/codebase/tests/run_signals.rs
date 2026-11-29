//! Milestone J2 acceptance check (MIS-0026): the processes of `codebase run` are really
//! stopped.
//!
//! The tasks run copies of this test binary (`support/run_fixture.rs`). A task that times out
//! is stopped with the grandchild it started, which would otherwise write a file after the
//! timeout; a task that ignores `SIGTERM` is killed after `--kill-grace`; `SIGINT` sent to
//! `codebase run` stops scheduling, stops the running group and exits 130, and a second one
//! kills a task that ignores the first. Every test checks, and fails, when a process it started
//! remains, and kills them in a guard (also on a panic). Windows has no signals: there the
//! timeout test runs (Codebase ends the tree with `taskkill`), the others are skipped.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::time::{Duration, Instant};

use run_fixture::{Guard, RunRepo, Test, code, err, fx, has_git, out, pid_in};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Generous: a loaded runner is slow to start processes.
const START: Duration = Duration::from_secs(30);
const EXIT: Duration = Duration::from_secs(60);

#[test]
fn a_timeout_stops_the_task_and_its_grandchild() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // `warm` runs the fixture once first (a fresh program can be slow to start the first time,
    // as when a scanner reads it); `hang` writes its pid only once its grandchild has written
    // its own, waiting up to 10 s for it.
    let contract = format!(
        "schema = 1\n\n[tasks.warm]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.hang]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"warm\"]\ntimeout = \"3s\"\n",
        fx("out:warm"),
        fx("grandchild:6000:late.txt,wait-file:10000:gc.pid,pid:fx.pid,sleep:30000")
    );
    let repo = RunRepo::new("timeout", &contract, &["a"])?;
    let pid_file = repo.project_file("a", "fx.pid");
    let grandchild_file = repo.project_file("a", "gc.pid");
    let mut guard = Guard::new(vec![pid_file.clone(), grandchild_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "hang", "--kill-grace", "500ms"], &[]))?;
    let grandchild = pid_in(&grandchild_file, START).ok_or("the grandchild did not start")?;
    let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
    let grandchild_seen = Instant::now();
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(
        err(&output).contains("timed out after 3s"),
        "{}",
        err(&output)
    );
    assert!(
        out(&output).contains("timed out   packages/a#hang"),
        "{}",
        out(&output)
    );
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "the task remains"
    );
    assert!(
        run_fixture::gone(grandchild, Duration::from_secs(10)),
        "the grandchild remains"
    );
    // The grandchild would write its file 6 s after it started: wait past that.
    let until = grandchild_seen + Duration::from_millis(7_500);
    std::thread::sleep(until.saturating_duration_since(Instant::now()));
    assert!(
        !repo.project_file("a", "late.txt").exists(),
        "the grandchild ran after the timeout"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[cfg(unix)]
fn interrupt(pid: u32) -> Test {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    Ok(())
}

/// A `script` that ignores `signal` (`TERM`, `INT`), then becomes the fixture with `actions`:
/// the disposition is inherited by `exec`.
#[cfg(unix)]
fn ignoring(signal: &str, actions: &str) -> String {
    format!(
        "trap '' {signal}; export {}={actions}; exec '{}' {}",
        run_fixture::ACTIONS,
        run_fixture::FX,
        run_fixture::TOOL_ARGS
    )
}

#[cfg(unix)]
#[test]
fn a_task_that_ignores_sigterm_is_killed_after_the_grace() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.stubborn]\nfor = \"*\"\nscript = '''{}'''\ntimeout = \"300ms\"\n",
        ignoring("TERM", "pid:fx.pid,sleep:30000")
    );
    let repo = RunRepo::new("term", &contract, &["a"])?;
    let pid_file = repo.project_file("a", "fx.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "stubborn", "--kill-grace", "700ms"], &[]))?;
    let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
    let output = guard.finish(EXIT)?;
    let stderr = err(&output);
    assert_eq!(code(&output), 1, "{}{stderr}", out(&output));
    let terminated = stderr
        .find("timed out after 300ms")
        .ok_or_else(|| format!("no termination request: {stderr}"))?;
    let killed = stderr
        .find("killing")
        .ok_or_else(|| format!("no kill: {stderr}"))?;
    assert!(terminated < killed, "{stderr}");
    assert!(stderr.contains("700ms"), "{stderr}");
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "the task remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[cfg(unix)]
#[test]
fn sigint_stops_scheduling_terminates_the_running_group_and_exits_130() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.first]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.second]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"first\"]\n",
        fx("pid:fx.pid,sleep:30000"),
        fx("write:second.txt")
    );
    let repo = RunRepo::new("int", &contract, &["a"])?;
    let pid_file = repo.project_file("a", "fx.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    // A long grace: the task must stop because of the SIGINT, not of a kill.
    guard.spawn(&mut repo.command(&["run", "second", "--jobs", "1", "--kill-grace", "1h"], &[]))?;
    let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
    interrupt(guard.pid().ok_or("no codebase")?)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 130, "{stdout}{stderr}");
    assert!(stdout.contains("interrupted packages/a#first"), "{stdout}");
    assert!(stdout.contains("skipped     packages/a#second"), "{stdout}");
    assert!(stderr.contains("interrupted"), "{stderr}");
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "the task remains"
    );
    assert!(
        !repo.project_file("a", "second.txt").exists(),
        "a task started after the interrupt"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_second_sigint_kills_a_task_that_ignores_the_first() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.deaf]\nfor = \"*\"\nscript = '''{}'''\n",
        ignoring("INT", "pid:fx.pid,sleep:30000")
    );
    let repo = RunRepo::new("int2", &contract, &["a"])?;
    let pid_file = repo.project_file("a", "fx.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "deaf", "--kill-grace", "1h"], &[]))?;
    let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
    let codebase = guard.pid().ok_or("no codebase")?;
    interrupt(codebase)?;
    // The task ignores the first one: it runs on, and Codebase waits for it.
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        run_fixture::alive(task),
        "the task stopped on the first SIGINT"
    );
    assert!(guard.running(), "codebase did not wait for the task");
    interrupt(codebase)?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("killing"), "{}", err(&output));
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "the task remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[cfg(unix)]
fn signal(pid: u32, signal: rustix::process::Signal) -> Test {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, signal)?;
    Ok(())
}

/// SIGTERM and SIGHUP to `codebase run` act as a first Ctrl-C: the groups are asked to stop,
/// Codebase waits for them and exits 130.
#[cfg(unix)]
#[test]
fn sigterm_and_sighup_to_codebase_stop_the_tasks_and_exit_130() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, sent) in [
        ("term", rustix::process::Signal::TERM),
        ("hup", rustix::process::Signal::HUP),
    ] {
        let contract = format!(
            "schema = 1\n\n[tasks.long]\nfor = \"*\"\nrun = '''{}'''\n",
            fx("pid:fx.pid,sleep:30000")
        );
        let repo = RunRepo::new(label, &contract, &["a"])?;
        let pid_file = repo.project_file("a", "fx.pid");
        let mut guard = Guard::new(vec![pid_file.clone()]);
        guard.spawn(&mut repo.command(&["run", "long", "--kill-grace", "1h"], &[]))?;
        let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
        signal(guard.pid().ok_or("no codebase")?, sent)?;
        let output = guard.finish(EXIT)?;
        assert_eq!(
            code(&output),
            130,
            "{label}: {}{}",
            out(&output),
            err(&output)
        );
        assert!(
            out(&output).contains("interrupted packages/a#long"),
            "{label}: {}",
            out(&output)
        );
        assert!(
            run_fixture::gone(task, Duration::from_secs(10)),
            "{label}: the task remains"
        );
        assert_eq!(guard.remaining(), Vec::<u32>::new());
    }
    Ok(())
}

/// A program that cannot be started, with retries without end: a Ctrl-C still stops the run.
#[cfg(unix)]
#[test]
fn ctrl_c_stops_the_retries_of_a_task_that_cannot_start() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.never]\nfor = \"*\"\nrun = \"./not-a-program\"\nretries = 4294967295\n";
    let repo = RunRepo::new("spin", contract, &["a"])?;
    // There, and not executable: every start fails.
    repo.write("packages/a/not-a-program", "not a program\n")?;
    let mut guard = Guard::new(Vec::new());
    guard.spawn(&mut repo.command(&["run", "never"], &[]))?;
    std::thread::sleep(Duration::from_secs(1));
    assert!(guard.running(), "codebase stopped before the interrupt");
    interrupt(guard.pid().ok_or("no codebase")?)?;
    // Short: a run that spins writes its errors fast, and they are kept in memory.
    let output = guard.finish(Duration::from_secs(15))?;
    assert_eq!(code(&output), 130, "{}", out(&output));
    let attempts = err(&output).matches("could not be started").count();
    // Spaced out: a few per second, not tens of thousands.
    assert!(attempts < 100, "{attempts} attempts in about a second");
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn the_signal_tests_are_unix_only() {
    eprintln!(
        "skipped: SIGTERM and SIGINT are Unix signals; on Windows a timeout ends the tree with taskkill, tested above"
    );
}
