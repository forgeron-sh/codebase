//! Fix round 1 of MIS-0026: the output of `codebase run` under pressure, and the arithmetic of
//! its slots.
//!
//! - A task that prints many short lines fast keeps the memory of the run bounded (the reader
//!   blocks on a full queue, the task on its pipe), and every line is printed.
//! - A Ctrl-C reaches a task that prints as fast as it can.
//! - A blocked standard output does not stop timeouts: the task's output is written by its own
//!   thread, never by the scheduler's.
//! - A closed standard output does not make `codebase run` or `codebase plan` panic: the exit
//!   code stays the real one and the tasks still run.
//! - A `script` starting with `-` is a script, not options of `sh`.
//! - A long line is printed in parts of at most 64 KiB, each cut on a character boundary.
//! - A task asking for `u32::MAX` cpus with `--jobs 4294967295` waits for the running task.

#[path = "support/run_fixture.rs"]
mod run_fixture;

#[cfg(unix)]
use std::io::{BufRead, BufReader, Read};
#[cfg(unix)]
use std::sync::mpsc;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use run_fixture::{Guard, pid_in};
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

#[cfg(unix)]
const START: Duration = Duration::from_secs(30);
#[cfg(unix)]
const EXIT: Duration = Duration::from_secs(60);

/// The peak resident memory of `codebase run`, a debug build, while one task prints 40 000
/// lines of 10 bytes that it reads only after 3 s. Measured at about 23 MiB with the bounded
/// queue; 172 MiB before it, when the queue had no bound and each line kept an 8 KiB buffer.
#[cfg(target_os = "linux")]
const PEAK_BOUND_KIB: u64 = 96 * 1024;

#[cfg(target_os = "linux")]
fn peak_kib(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
}

#[cfg(target_os = "linux")]
#[test]
fn many_short_lines_keep_the_memory_of_the_run_bounded() -> Test {
    use std::process::Stdio;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    const LINES: usize = 40_000;
    let contract = format!(
        "schema = 1\n\n[tasks.flood]\nfor = \"*\"\nrun = '''{}'''\n",
        fx(&format!("flood:{LINES}"))
    );
    let repo = RunRepo::new("memory", &contract, &["a"])?;
    // A safety net for the machine: 2 GiB of address space at most.
    let mut child = std::process::Command::new("sh")
        .args([
            "-c",
            "ulimit -v 2097152; exec \"$0\" run flood --jobs 1",
            env!("CARGO_BIN_EXE_codebase"),
        ])
        .current_dir(&repo.dir)
        .env("CODEBASE_HOME", &repo.home)
        .env_remove(run_fixture::ACTIONS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id();
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let mut stderr = child.stderr.take().ok_or("no stderr")?;
    // Read late: meanwhile the task prints faster than anything is written.
    let reader = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        let mut text = String::new();
        stdout.read_to_string(&mut text).ok();
        text
    });
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).ok();
        text
    });
    let start = Instant::now();
    let mut peak = 0;
    let status = loop {
        if let Some(kib) = peak_kib(pid) {
            peak = peak.max(kib);
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > Duration::from_secs(120) {
            child.kill().ok();
            child.wait().ok();
            return Err("codebase did not exit".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let text = reader.join().map_err(|_| "reader")?;
    let errors = errors.join().map_err(|_| "errors")?;
    assert_eq!(status.code(), Some(0), "{errors}");
    let lines = text
        .lines()
        .filter(|line| *line == "packages/a#flood | abcdefghij")
        .count();
    assert_eq!(lines, LINES, "every line is printed");
    assert!(
        peak > 0 && peak < PEAK_BOUND_KIB,
        "peak resident memory {peak} KiB, bound {PEAK_BOUND_KIB} KiB"
    );
    eprintln!("peak resident memory of codebase run: {peak} KiB");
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

#[cfg(unix)]
#[test]
fn a_ctrl_c_reaches_a_task_that_prints_as_fast_as_it_can() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.flood]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("pid:fx.pid,flood:0")
    );
    let repo = RunRepo::new("intflood", &contract, &["a"])?;
    let pid_file = repo.project_file("a", "fx.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "flood", "--kill-grace", "1h"], &[]))?;
    let task = pid_in(&pid_file, START).ok_or("the task did not start")?;
    std::thread::sleep(Duration::from_millis(300));
    interrupt(guard.pid().ok_or("no codebase")?)?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 130, "{}", err(&output));
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "the task remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

/// Kills the process when dropped.
#[cfg(unix)]
struct Killed(std::process::Child);

#[cfg(unix)]
impl Drop for Killed {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

#[cfg(unix)]
#[test]
fn a_blocked_standard_output_does_not_stop_a_timeout() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.flood]\nfor = \"*\"\nrun = '''{}'''\ntimeout = \"1s\"\n",
        fx("pid:fx.pid,flood:0")
    );
    let repo = RunRepo::new("blocked", &contract, &["a"])?;
    let _guard = Guard::new(vec![repo.project_file("a", "fx.pid")]);
    let mut child = Killed(
        repo.command(&["run", "flood", "--kill-grace", "1s"], &[])
            .spawn()?,
    );
    // Nobody reads the standard output for now.
    let stdout = child.0.stdout.take().ok_or("no stdout")?;
    let stderr = child.0.stderr.take().ok_or("no stderr")?;
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut seen = Vec::new();
    let mut timed_out = false;
    while start.elapsed() < Duration::from_secs(20) {
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(100)) {
            timed_out |= line.contains("timed out after 1s");
            seen.push(line);
            if timed_out {
                break;
            }
        }
    }
    assert!(
        timed_out,
        "no timeout while the output is blocked: {seen:?}"
    );
    // Now the output is read, and the run ends.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let mut stdout = stdout;
        stdout.read_to_string(&mut text).ok();
        text
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if start.elapsed() > EXIT {
            return Err("codebase did not exit".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = reader.join().map_err(|_| "reader")?;
    assert_eq!(status.code(), Some(1));
    assert!(
        text.contains("timed out   packages/a#flood"),
        "summary missing"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_closed_standard_output_neither_panics_nor_stops_the_tasks() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.ok]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("out:one,out:two,out:three,write:done.txt")
    );
    let repo = RunRepo::new("closed", &contract, &["a"])?;
    for args in [&["run", "ok"][..], &["plan", "ok"]] {
        let mut child = repo.command(args, &[]).spawn()?;
        // The reader goes away at once, as `| head -0` would.
        drop(child.stdout.take());
        let output = child.wait_with_output()?;
        let stderr = err(&output);
        assert_eq!(code(&output), 0, "{args:?}: {stderr}");
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
    }
    assert!(
        repo.project_file("a", "done.txt").exists(),
        "the task did not run"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_script_starting_with_a_dash_is_a_script() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let tail = format!(
        "2>/dev/null; export {}=out:ran; exec '{}' {}",
        run_fixture::ACTIONS,
        run_fixture::FX,
        run_fixture::TOOL_ARGS
    );
    let contract = format!(
        "schema = 1\n\n[tasks.dash]\nfor = \"*\"\nscript = '''-x {tail}'''\n\n[tasks.long]\nfor = \"*\"\nscript = '''--version {tail}'''\n"
    );
    let repo = RunRepo::new("dash", &contract, &["a"])?;
    let output = repo.run(&["run", "dash", "long"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));
    assert!(stdout.contains("packages/a#dash | ran"), "{stdout}");
    assert!(stdout.contains("packages/a#long | ran"), "{stdout}");
    Ok(())
}

#[test]
fn a_long_line_is_printed_in_parts_of_64_kib_cut_between_characters() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // 70 000 euro signs, 3 bytes each: 210 000 bytes, and 65 536 is no multiple of 3.
    let contract = format!(
        "schema = 1\n\n[tasks.long]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("long:70000:\u{20ac}")
    );
    let repo = RunRepo::new("longline", &contract, &["a"])?;
    let output = repo.run(&["run", "long"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let parts: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("packages/a#long | "))
        .filter(|part| part.starts_with('\u{20ac}'))
        .collect();
    assert!(parts.len() >= 4, "{} parts", parts.len());
    for part in &parts {
        assert!(part.len() <= 64 * 1024, "a part of {} bytes", part.len());
        assert!(!part.contains('\u{fffd}'), "a character was cut");
    }
    assert!(
        parts
            .iter()
            .take(parts.len() - 1)
            .all(|p| p.len() > 64 * 1024 - 4),
        "the parts are as long as allowed"
    );
    assert_eq!(parts.concat(), "\u{20ac}".repeat(70_000));
    Ok(())
}

#[test]
fn a_task_asking_for_every_slot_waits_for_the_running_one_whatever_the_numbers() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // `a-first` comes first by name; `big` asks for u32::MAX cpus and checks that `a-first` is
    // done when it starts.
    let contract = format!(
        "schema = 1\n\n[tasks.a-first]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.big]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ cpus = 4294967295 }}\n",
        fx("sleep:300,write:first.done"),
        fx("require:first.done")
    );
    let repo = RunRepo::new("slots", &contract, &["a"])?;
    let output = repo.run(&["run", "a-first", "big", "--jobs", "4294967295"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert!(out(&output).contains("2 tasks: 2 ok"), "{}", out(&output));
    Ok(())
}
