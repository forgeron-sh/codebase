//! Milestones P2 and P3 of MIS-0122: `codebase run` starts a service (`persistent = true`),
//! waits for its `ready_when` before the tasks that need it, runs several services together with
//! their prefixes, and stops them all, leaving no process (DEC-0080).
//!
//! The tasks are `sh` scripts that use `printf`, `sleep` and `exec`, which every POSIX system
//! has. A script writes its process id to a file; every test checks, by those ids, that nothing
//! is left after the run, and a guard kills what a failed test leaves. Unix only: Windows has
//! no `sh` here and its signals are not the same.
#![cfg(unix)]

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::net::TcpListener;
use std::time::Duration;

use run_fixture::{Guard, RunRepo, Test, code, err, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

const START: Duration = Duration::from_secs(30);
const EXIT: Duration = Duration::from_secs(60);

fn interrupt(pid: u32) -> Test {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    Ok(())
}

/// A service whose script writes its pid, prints `up`, and sleeps; `ready` is the table.
fn service(name: &str, ready: &str) -> String {
    format!(
        "[tasks.{name}]\nfor = \"*\"\npersistent = true\nscript = \"printf 'up\\\\n'; echo $$ > {name}.pid; exec sleep 60\"\nready_when = {ready}\n\n"
    )
}

fn pid_files(repo: &RunRepo, projects: &[&str], names: &[&str]) -> Vec<std::path::PathBuf> {
    projects
        .iter()
        .flat_map(|p| names.iter().map(move |n| (*p, *n)))
        .map(|(p, n)| repo.project_file(p, &format!("{n}.pid")))
        .collect()
}

#[test]
fn a_dependant_starts_after_the_ready_line_and_the_service_stops_at_the_end() -> Test {
    if !has_git() {
        return Ok(());
    }
    // The service logs `svc` just before it prints the line `listening`; the test logs `test`.
    let contract = format!(
        "schema = 1\n\n[tasks.dev]\nfor = \"*\"\npersistent = true\nscript = \"sleep 1; echo svc >> ../../order.log; printf 'listening\\\\n'; echo $$ > dev.pid; exec sleep 60\"\nready_when = {{ log = \"listening\", timeout = \"30s\" }}\n\n[tasks.test]\nfor = \"*\"\nscript = \"echo test >> ../../order.log\"\nneeds = [\"dev\"]\n"
    );
    let repo = RunRepo::new("svc-order", &contract, &["a"])?;
    let files = pid_files(&repo, &["a"], &["dev"]);
    let mut guard = Guard::new(files.clone());
    guard.spawn(&mut repo.command(&["run", "test", "--no-cache"], &[]))?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    let order = std::fs::read_to_string(repo.dir.join("order.log"))?;
    assert_eq!(
        order, "svc\ntest\n",
        "the test started before the ready line"
    );
    assert!(
        stderr.contains("codebase: packages/a#dev: ready (log \"listening\") after "),
        "{stderr}"
    );
    assert!(
        stderr.contains("codebase: packages/a#dev: stopped (nothing needs it any more)"),
        "{stderr}"
    );
    assert!(stdout.contains("packages/a#dev | listening") || stdout.contains("listening"));
    let line = |what: &str| {
        stdout
            .lines()
            .find(|l| l.starts_with(what) && l.contains("packages/a#dev"))
            .map(str::to_owned)
    };
    assert!(line("stopped").is_some(), "{stdout}");
    assert!(stdout.contains("ok          packages/a#test"), "{stdout}");
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_port_probe_waits_for_a_listener_the_test_opens() -> Test {
    if !has_git() {
        return Ok(());
    }
    let port = {
        let probe = TcpListener::bind("127.0.0.1:0")?;
        probe.local_addr()?.port()
    };
    let contract = format!(
        "schema = 1\n\n[tasks.dev]\nfor = \"*\"\npersistent = true\nscript = \"echo $$ > dev.pid; exec sleep 60\"\nready_when = {{ port = {port}, timeout = \"30s\" }}\n\n[tasks.test]\nfor = \"*\"\nscript = \"echo ran > ran.txt\"\nneeds = [\"dev\"]\n"
    );
    let repo = RunRepo::new("svc-port", &contract, &["a"])?;
    let mut guard = Guard::new(pid_files(&repo, &["a"], &["dev"]));
    guard.spawn(&mut repo.command(&["run", "test", "--no-cache"], &[]))?;
    run_fixture::pid_in(&repo.project_file("a", "dev.pid"), START).ok_or("no service")?;
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        !repo.project_file("a", "ran.txt").exists(),
        "the dependant started before the port was open"
    );
    let _listener = TcpListener::bind(("127.0.0.1", port))?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert!(repo.project_file("a", "ran.txt").exists());
    assert!(err(&output).contains(&format!("ready (port {port}) after ")));
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_service_that_never_becomes_ready_times_out_and_its_dependant_is_skipped() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n{}[tasks.test]\nfor = \"*\"\nscript = \"echo ran > ran.txt\"\nneeds = [\"dev\"]\n",
        service("dev", "{ log = \"never printed\", timeout = \"1s\" }")
    );
    let repo = RunRepo::new("svc-timeout", &contract, &["a"])?;
    let mut guard = Guard::new(pid_files(&repo, &["a"], &["dev"]));
    guard.spawn(&mut repo.command(&["run", "test", "--no-cache", "--kill-grace", "500ms"], &[]))?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(
        stderr.contains("codebase: packages/a#dev: not ready after 1s"),
        "{stderr}"
    );
    assert!(stderr.contains("CBK-0685"), "{stderr}");
    assert!(stdout.contains("timed out   packages/a#dev"), "{stdout}");
    assert!(stdout.contains("skipped     packages/a#test"), "{stdout}");
    assert!(!repo.project_file("a", "ran.txt").exists());
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn two_held_services_print_with_prefixes_and_ctrl_c_stops_both() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n{}",
        service("dev", "{ log = \"up\", timeout = \"30s\" }")
    );
    let repo = RunRepo::new("svc-held", &contract, &["a", "b"])?;
    let files = pid_files(&repo, &["a", "b"], &["dev"]);
    let mut guard = Guard::new(files.clone());
    guard.spawn(&mut repo.command(&["run", "dev", "--no-cache"], &[]))?;
    let pids: Vec<u32> = files
        .iter()
        .map(|f| run_fixture::pid_in(f, START).ok_or("a service did not start"))
        .collect::<Result<_, _>>()?;
    std::thread::sleep(Duration::from_millis(1000));
    assert!(guard.running(), "the run ended by itself");
    interrupt(guard.pid().ok_or("no pid")?)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 130, "{stdout}{stderr}");
    assert!(
        stdout.lines().any(|l| l == "packages/a#dev | up"),
        "{stdout}"
    );
    assert!(
        stdout.lines().any(|l| l == "packages/b#dev | up"),
        "{stdout}"
    );
    assert!(stderr.contains("packages/a#dev: ready"), "{stderr}");
    assert!(stderr.contains("packages/b#dev: ready"), "{stderr}");
    for pid in pids {
        assert!(
            run_fixture::gone(pid, Duration::from_secs(10)),
            "{pid} remains"
        );
    }
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_service_that_exits_by_itself_fails_the_run_and_stops_the_other() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n{}[tasks.crash]\nfor = \"*\"\npersistent = true\nscript = \"printf 'boot\\\\n'; sleep 1; exit 0\"\nready_when = {{ log = \"boot\", timeout = \"30s\" }}\n",
        service("dev", "{ log = \"up\", timeout = \"30s\" }")
    );
    let repo = RunRepo::new("svc-crash", &contract, &["a"])?;
    let mut guard = Guard::new(pid_files(&repo, &["a"], &["dev"]));
    guard.spawn(&mut repo.command(
        &["run", "dev", "crash", "--no-cache", "--kill-grace", "1s"],
        &[],
    ))?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(stderr.contains("CBK-0686"), "{stderr}");
    assert!(stderr.contains("packages/a#crash"), "{stderr}");
    assert!(stdout.contains("failed      packages/a#crash"), "{stdout}");
    assert!(stdout.contains("interrupted packages/a#dev"), "{stdout}");
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn with_continue_the_other_service_keeps_running_after_one_ended() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n{}[tasks.crash]\nfor = \"*\"\npersistent = true\nscript = \"printf 'boot\\\\n'; sleep 1; exit 3\"\nready_when = {{ log = \"boot\", timeout = \"30s\" }}\n",
        service("dev", "{ log = \"up\", timeout = \"30s\" }")
    );
    let repo = RunRepo::new("svc-continue", &contract, &["a"])?;
    let files = pid_files(&repo, &["a"], &["dev"]);
    let mut guard = Guard::new(files.clone());
    guard.spawn(&mut repo.command(&["run", "dev", "crash", "--no-cache", "--continue"], &[]))?;
    let pid = run_fixture::pid_in(&files[0], START).ok_or("no service")?;
    std::thread::sleep(Duration::from_millis(2500));
    assert!(guard.running(), "the run ended while a held service ran");
    assert!(run_fixture::alive(pid), "the other service was stopped");
    interrupt(guard.pid().ok_or("no pid")?)?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    assert!(
        out(&output).contains("failed      packages/a#crash"),
        "{}",
        out(&output)
    );
    assert!(run_fixture::gone(pid, Duration::from_secs(10)));
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_service_whose_program_is_missing_is_refused_as_any_task() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.dev]\nfor = \"*\"\npersistent = true\nrun = \"no-such-program-mis-0122\"\nready_when = { log = \"x\" }\n";
    let repo = RunRepo::new("svc-missing", contract, &["a"])?;
    let output = repo.run(&["run", "dev", "--no-cache"], &[])?;
    assert_eq!(code(&output), 4, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0533"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_task_that_could_never_get_a_slot_is_a_plan_error_before_anything_starts() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n{}[tasks.test]\nfor = \"*\"\nscript = \"echo ran > ran.txt\"\nneeds = [\"dev\"]\n",
        service("dev", "{ log = \"up\", timeout = \"30s\" }")
    );
    let repo = RunRepo::new("svc-slots", &contract, &["a"])?;
    let output = repo.run(&["run", "test", "--no-cache", "--jobs", "1"], &[])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0687"), "{}", err(&output));
    assert!(!repo.project_file("a", "dev.pid").exists());
    assert!(!repo.project_file("a", "ran.txt").exists());
    // With room for both it runs.
    let output = repo.run(&["run", "test", "--no-cache", "--jobs", "2"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    Ok(())
}
