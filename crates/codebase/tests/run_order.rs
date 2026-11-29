//! Fix round 2 of MIS-0026: the order and the completeness of the output of `codebase run`.
//!
//! - F1: a task that ended on its own is read to the end of its output, however late the
//!   reader of Codebase's standard output is; the summary comes after its last line.
//! - F2: with both streams in one pipe, every line of the tasks and every line of Codebase
//!   comes before the summary.
//! - F3: with both streams in one pipe, the lines of two tasks never mix inside a line.
//! - F4: when nobody reads the output and the work is done, a signal ends Codebase at once
//!   with the exit code of the run.
//! - F5: Codebase's own lines are capped while the output is not read; it says how many it
//!   dropped.
//! - A CR read on its own after 65 536 bytes does not make an empty line; a NUL in a `script`
//!   is refused before anything runs.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::io::Read;
use std::process::Command;
use std::time::Duration;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Runs `command` with its standard output and error in one pipe, read only after `pause`;
/// returns what was read and the exit code.
fn run_shared(
    mut command: Command,
    pause: Duration,
) -> Result<(String, i32), Box<dyn std::error::Error>> {
    let (mut reader, writer) = std::io::pipe()?;
    command.stdout(writer.try_clone()?).stderr(writer);
    let mut child = command.spawn()?;
    // Our copies of the write end go with the command.
    drop(command);
    let read = std::thread::spawn(move || {
        std::thread::sleep(pause);
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).ok();
        bytes
    });
    let status = child.wait()?;
    let bytes = read.join().map_err(|_| "reader")?;
    Ok((
        String::from_utf8_lossy(&bytes).replace("\r\n", "\n"),
        status.code().unwrap_or(-1),
    ))
}

/// The position of the totals line of the summary, and the number of lines.
fn totals(text: &str) -> (Option<usize>, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains(" tasks: ") || l.contains(" task: "));
    (at, lines.len())
}

#[test]
fn a_task_that_ended_is_read_to_its_end_however_late_the_reader() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    const LINES: usize = 15_000;
    let contract = format!(
        "schema = 1\n\n[tasks.mid]\nfor = \"*\"\nrun = '''{}'''\n",
        fx(&format!("flood:{LINES},out:LAST"))
    );
    let repo = RunRepo::new("late", &contract, &["a"])?;
    let mut command = repo.command(&["run", "mid"], &[]);
    command.stderr(std::process::Stdio::null());
    let (text, exit) = run_shared(command, Duration::from_secs(5))?;
    assert_eq!(exit, 0);
    let lines: Vec<&str> = text.lines().collect();
    let flood = lines
        .iter()
        .filter(|l| **l == "packages/a#mid | abcdefghij")
        .count();
    assert_eq!(flood, LINES, "lines lost");
    let last = lines
        .iter()
        .position(|l| *l == "packages/a#mid | LAST")
        .ok_or("LAST is missing")?;
    let (summary, count) = totals(&text);
    let summary = summary.ok_or("no summary")?;
    assert!(last < summary, "the summary comes before the last line");
    assert_eq!(summary + 1, count, "the totals end the output");
    Ok(())
}

#[test]
fn with_both_streams_in_one_pipe_the_summary_comes_after_every_line() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    const LINES: usize = 100_000;
    let contract = format!(
        "schema = 1\n\n[tasks.errs]\nfor = \"*\"\nrun = '''{}'''\n",
        fx(&format!("flood-err:{LINES},exit:1"))
    );
    let repo = RunRepo::new("errs", &contract, &["a"])?;
    let (text, exit) = run_shared(repo.command(&["run", "errs"], &[]), Duration::ZERO)?;
    assert_eq!(exit, 1);
    let lines: Vec<&str> = text.lines().collect();
    let (summary, count) = totals(&text);
    let summary = summary.ok_or("no summary")?;
    assert_eq!(summary + 1, count, "the totals end the output");
    let errors = lines
        .iter()
        .take(summary)
        .filter(|l| **l == "packages/a#errs | ERRERRERR")
        .count();
    assert_eq!(errors, LINES, "lines of the task after the summary");
    let failed = lines
        .iter()
        .position(|l| l.starts_with("codebase: packages/a#errs: failed"))
        .ok_or("no failed line")?;
    assert!(failed < summary, "Codebase's line comes after the summary");
    Ok(())
}

#[test]
fn with_both_streams_in_one_pipe_lines_of_two_tasks_never_mix() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Lines longer than PIPE_BUF (4 096 bytes), whose writes a pipe does not keep whole. The
    // output is counted as it is read, not kept: about 160 MB go through the pipe.
    const LINES: usize = 20_000;
    let contract = format!(
        "schema = 1\n\n[tasks.ila]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.ilb]\nfor = \"*\"\nrun = '''{}'''\n",
        fx(&format!("longs:{LINES}:4100:A")),
        fx(&format!("longs-err:{LINES}:4100:B"))
    );
    let repo = RunRepo::new("mix", &contract, &["a"])?;
    let mut command = repo.command(&["run", "ila", "ilb", "--jobs", "2"], &[]);
    let (reader, writer) = std::io::pipe()?;
    command.stdout(writer.try_clone()?).stderr(writer);
    let mut child = command.spawn()?;
    drop(command);
    let count = std::thread::spawn(move || {
        use std::io::BufRead;
        let a = format!("packages/a#ila | {}", "A".repeat(4100));
        let b = format!("packages/a#ilb | {}", "B".repeat(4100));
        let (mut whole, mut damaged) = (0_usize, 0_usize);
        for line in std::io::BufReader::new(reader).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line);
            if line == a || line == b {
                whole += 1;
            } else if line.contains("AAAA") || line.contains("BBBB") {
                damaged += 1;
            }
        }
        (whole, damaged)
    });
    let status = child.wait()?;
    let (whole, damaged) = count.join().map_err(|_| "reader")?;
    assert_eq!(status.code(), Some(0));
    assert_eq!(damaged, 0, "{damaged} lines mixed");
    assert_eq!(whole, 2 * LINES);
    Ok(())
}

/// A blocked consumer, a run whose work is done: a signal ends Codebase with the run's code.
#[cfg(unix)]
#[test]
fn a_signal_ends_the_wait_for_an_output_nobody_reads() -> Test {
    use std::io::{BufRead, BufReader};
    use std::time::Instant;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, signal) in [
        ("flush-term", rustix::process::Signal::TERM),
        ("flush-int", rustix::process::Signal::INT),
    ] {
        let contract = format!(
            "schema = 1\n\n[tasks.bigto]\nfor = \"*\"\nrun = '''{}'''\ntimeout = \"1s\"\n",
            fx("pid:fx.pid,flood:0")
        );
        let repo = RunRepo::new(label, &contract, &["a"])?;
        let _guard = run_fixture::Guard::new(vec![repo.project_file("a", "fx.pid")]);
        let mut child = repo
            .command(&["run", "bigto", "--kill-grace", "500ms"], &[])
            .spawn()?;
        // The standard output is never read.
        let _stdout = child.stdout.take();
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (sender, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let start = Instant::now();
        let mut timed_out = false;
        while !timed_out && start.elapsed() < Duration::from_secs(30) {
            if let Ok(line) = lines.recv_timeout(Duration::from_millis(100)) {
                timed_out = line.contains("timed out after 1s");
            }
        }
        assert!(timed_out, "{label}: the task did not time out");
        // Past the drain of the stopped task: only the output is left.
        std::thread::sleep(Duration::from_secs(5));
        let pid = i32::try_from(child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .ok_or("no pid")?;
        rustix::process::kill_process(pid, signal)?;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() > Duration::from_secs(20) {
                child.kill().ok();
                child.wait().ok();
                return Err(format!("{label}: codebase ignored the signal").into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(status.code(), Some(1), "{label}: the run's own code");
    }
    Ok(())
}

/// Codebase's lines while nobody reads the standard error: capped, and the drop is said.
#[cfg(unix)]
#[test]
fn codebase_lines_are_capped_while_the_output_is_not_read() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // A long project name makes long lines: each failed attempt says two of them, about 2 MB
    // in all for the 3 001 attempts, past the cap of 1 MiB. Each attempt leaves a byte.
    let project = "p".repeat(240);
    let contract = "schema = 1\n\n[tasks.fails]\nfor = \"*\"\nscript = \"printf x >> count.txt; exit 127\"\nretries = 3000\n";
    let repo = RunRepo::new("cap", contract, &[&project])?;
    let count = repo.project_file(&project, "count.txt");
    let mut child = repo
        .command(&["run", "fails", "--jobs", "1"], &[])
        .spawn()?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let mut stderr = child.stderr.take().ok_or("no stderr")?;
    // Nobody reads until every attempt is made, then everything is read.
    let start = std::time::Instant::now();
    while std::fs::metadata(&count).map_or(0, |m| m.len()) < 3001 {
        if start.elapsed() > Duration::from_secs(120) {
            child.kill().ok();
            child.wait().ok();
            return Err("the attempts did not end".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).ok();
        text
    });
    let mut text = String::new();
    stdout.read_to_string(&mut text)?;
    let status = child.wait()?;
    let errors = errors.join().map_err(|_| "errors")?;
    assert_eq!(status.code(), Some(1));
    assert!(
        errors.contains("lines dropped because the output was not read"),
        "no drop said: {} bytes of errors",
        errors.len()
    );
    assert!(text.contains("1 task: 0 ok"), "{text}");
    Ok(())
}

#[test]
fn a_cr_read_alone_after_65_536_bytes_makes_no_empty_line() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.cr]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("cr-split")
    );
    let repo = RunRepo::new("cr", &contract, &["a"])?;
    let output = repo.run(&["run", "cr"], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    let lines: Vec<&str> = stdout.lines().collect();
    let long = format!("packages/a#cr | {}", "a".repeat(65_536));
    let at = lines
        .iter()
        .position(|l| *l == long)
        .ok_or("the line of 65 536 bytes is missing")?;
    assert_ne!(
        lines.get(at + 1).copied(),
        Some("packages/a#cr |"),
        "an empty line after it"
    );
    Ok(())
}

#[test]
fn a_nul_in_a_script_is_refused_before_anything_runs() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.marker]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.bad]\nfor = \"*\"\nscript = \"echo a\\u0000b\"\nretries = 3\n",
        fx("write:started.txt")
    );
    let repo = RunRepo::new("nul", &contract, &["a"])?;
    let output = repo.run(&["run", "marker", "bad"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{stderr}");
    assert!(stderr.contains("CBK-0535"), "{stderr}");
    assert!(stderr.contains("packages/a#bad"), "{stderr}");
    assert!(!repo.project_file("a", "started.txt").exists());
    Ok(())
}
