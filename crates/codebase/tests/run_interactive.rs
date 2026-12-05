//! Milestones I1 to I3 of MIS-0123: `codebase run` gives the terminal to a task with
//! `interactive = true` (DEC-0080 section 6): at most one is selected, it is never cached, it
//! runs alone with the standard input, output and error of the run, nothing prefixed or
//! captured, and Ctrl-C reaches it directly.
//!
//! The tests have no terminal: they check what a pipe can show. The tasks are `sh` scripts
//! (`printf`, `sleep`, `cat`, `exec`), which every POSIX system has; every test checks, by the
//! process ids the scripts write, that nothing is left after the run. Unix only.
#![cfg(unix)]

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::fs;
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::time::Duration;

use run_fixture::{Guard, RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

fn cache_of(doc: &Value, id: &str) -> Value {
    doc["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == id))
        .map_or(Value::Null, |t| t["cache"].clone())
}

#[test]
fn two_interactive_tasks_selected_are_a_plan_error_and_nothing_starts() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\nscript = \"echo ran > ran.txt\"\n\n[tasks.build]\nfor = \"*\"\nscript = \"echo built > built.txt\"\n";
    let repo = RunRepo::new("ia-two", contract, &["a", "b"])?;
    let output = repo.run(&["run", "shell", "build", "--no-cache"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(stderr.contains("CBK-0690"), "{stderr}");
    assert!(
        stderr.contains("packages/a#shell") && stderr.contains("packages/b#shell"),
        "the message names both tasks: {stderr}"
    );
    for project in ["a", "b"] {
        assert!(!repo.project_file(project, "ran.txt").exists());
        assert!(
            !repo.project_file(project, "built.txt").exists(),
            "an ordinary task started before the plan was refused"
        );
    }
    // One interactive task is not an error, even when several projects define it.
    let output = repo.run(&["run", "packages/a#shell", "--no-cache"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert!(repo.project_file("a", "ran.txt").exists());
    assert!(!repo.project_file("b", "ran.txt").exists());
    Ok(())
}

#[test]
fn an_interactive_task_is_never_cached_and_one_that_needs_it_is() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.build]\nfor = \"*\"\ninputs = [\"package.json\"]\nscript = \"echo b >> ../../count-build\"\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\ninputs = [\"package.json\"]\nneeds = [\"build\"]\nscript = \"echo s >> ../../count-shell\"\n\n[tasks.after]\nfor = \"*\"\ninputs = [\"package.json\"]\nneeds = [\"shell\"]\nscript = \"echo a >> ../../count-after\"\n";
    let repo = RunRepo::new("ia-cache", contract, &["a"])?;
    let json = repo.root.join("run.json");
    let json_arg = json.to_string_lossy().into_owned();
    let lines =
        |name: &str| fs::read_to_string(repo.dir.join(name)).map_or(0, |t| t.lines().count());
    for round in 1..=2 {
        let output = repo.run(&["run", "after", "--cache", "--json", &json_arg], &[])?;
        assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
        let doc: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
        let shell = cache_of(&doc, "packages/a#shell");
        assert_eq!(shell["status"], "uncacheable", "{doc}");
        assert!(
            shell["reason"]
                .as_str()
                .is_some_and(|reason| reason.contains("interactive")),
            "{doc}"
        );
        // The task it needs and the task that needs it are cached as before.
        let (build, after) = if round == 1 {
            ("miss", "miss")
        } else {
            ("hit", "hit")
        };
        assert_eq!(cache_of(&doc, "packages/a#build")["status"], build, "{doc}");
        assert_eq!(cache_of(&doc, "packages/a#after")["status"], after, "{doc}");
        // The interactive task ran for real each time.
        assert_eq!(lines("count-shell"), round);
        assert_eq!(lines("count-build"), 1);
        assert_eq!(lines("count-after"), 1);
    }
    Ok(())
}

const LINE: &str = "codebase: packages/a#shell: interactive, the terminal is yours";

#[test]
fn the_output_is_not_prefixed_and_the_task_reads_the_runs_standard_input() -> Test {
    if !has_git() {
        return Ok(());
    }
    // The task prints a line, a coloured line (its escape sequences must reach the run's output
    // as they are, a captured line would have them escaped), what it reads, a line on standard
    // error, and a last line with no end of line.
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"packages/a\"\ninteractive = true\nscript = \"printf 'hello\\\\n'; printf '\\\\033[31mred\\\\033[0m\\\\n'; cat; echo oops >&2; printf 'no-newline'\"\n";
    let repo = RunRepo::new("ia-io", contract, &["a"])?;
    let input = repo.root.join("input.txt");
    fs::write(&input, "typed one\ntyped two\n")?;
    let output = repo
        .command(&["run", "shell", "--no-cache"], &[])
        .stdin(Stdio::from(fs::File::open(&input)?))
        .output()?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(
        stdout.starts_with("hello\n\u{1b}[31mred\u{1b}[0m\ntyped one\ntyped two\nno-newline"),
        "the bytes of the task did not reach the run's standard output as they are: {stdout:?}"
    );
    assert!(
        !stdout.contains("packages/a#shell |") && !stderr.contains("packages/a#shell |"),
        "a line is prefixed: {stdout}{stderr}"
    );
    assert!(stderr.contains("oops\n"), "{stderr:?}");
    assert!(!stderr.contains("a#shell | oops"), "{stderr}");
    assert_eq!(stderr.matches(LINE).count(), 1, "{stderr}");
    assert!(stdout.contains("ok          packages/a#shell"), "{stdout}");
    Ok(())
}

#[test]
fn nothing_runs_beside_it_and_the_tasks_that_need_it_start_after_it() -> Test {
    if !has_git() {
        return Ok(());
    }
    let marks = std::env::temp_dir().join(format!("cbr-ia-marks-{}", std::process::id()));
    fs::create_dir_all(&marks)?;
    let dir = marks.to_string_lossy().into_owned();
    // `pre` and `other` are ordinary and short; `post` needs the interactive task; `shell`
    // lasts long enough for anything allowed beside it to show in the log.
    let contract = format!(
        "schema = 1\n\n[tasks.pre]\nfor = \"*\"\nrun = \'\'\'{pre}\'\'\'\n\n[tasks.shell]\nfor = \"packages/a\"\ninteractive = true\nneeds = [\"pre\"]\nrun = \'\'\'{shell}\'\'\'\n\n[tasks.other]\nfor = \"*\"\nrun = \'\'\'{other}\'\'\'\n\n[tasks.post]\nfor = \"packages/a\"\nneeds = [\"shell\"]\nrun = \'\'\'{post}\'\'\'\n",
        pre = fx(&format!("enter:9:-:{dir},sleep:100,leave:-:{dir}")),
        shell = fx(&format!("enter:1:shell:{dir},sleep:1500,leave:shell:{dir}")),
        other = fx(&format!("enter:9:-:{dir},sleep:200,leave:-:{dir}")),
        post = fx(&format!("enter:9:post:{dir},leave:post:{dir}")),
    );
    let repo = RunRepo::new("ia-excl", &contract, &["a", "b"])?;
    let output = repo.run(&["run", "shell", "post", "other", "--no-cache"], &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    let log = fs::read_to_string(marks.join("log")).unwrap_or_default();
    let overlaps: Vec<String> = fs::read_dir(&marks)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".overlap"))
        .collect();
    fs::remove_dir_all(&marks).ok();
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    // `enter <name> <running>` and `leave <name>`, in the order they were written.
    let events: Vec<(&str, &str)> = log
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?, words.next()?))
        })
        .collect();
    let at = |what: (&str, &str)| events.iter().position(|e| *e == what);
    let enter = at(("enter", "shell")).ok_or(format!("the shell did not start: {log}"))?;
    let leave = at(("leave", "shell")).ok_or(format!("the shell did not end: {log}"))?;
    assert_eq!(
        leave,
        enter + 1,
        "something ran beside the interactive task: {log}"
    );
    assert!(overlaps.is_empty(), "{overlaps:?}: {log}");
    let post = at(("enter", "post")).ok_or(format!("post did not run: {log}"))?;
    assert!(post > leave, "post started before the shell ended: {log}");
    // The task it needs ran before it.
    assert!(enter >= 2, "the shell started before `pre` ended: {log}");
    assert_eq!(stderr.matches(LINE).count(), 1, "{stderr}");
    Ok(())
}

const START: Duration = Duration::from_secs(30);
const EXIT: Duration = Duration::from_secs(60);

/// `SIGINT` to the whole process group of the run, as a terminal sends a Ctrl-C to its
/// foreground group. The run was started as the leader of its own group, so the test is not in
/// it.
fn ctrl_c(run: u32) -> Test {
    let pid = i32::try_from(run)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process_group(pid, rustix::process::Signal::INT)?;
    Ok(())
}

/// The run, in a group of its own, with the task's pid file watched.
fn start(
    repo: &RunRepo,
    args: &[&str],
    pid_file: &std::path::Path,
) -> Result<(Guard, u32), Box<dyn std::error::Error>> {
    let mut guard = Guard::new(vec![pid_file.to_path_buf()]);
    let mut command = repo.command(args, &[]);
    command.process_group(0);
    guard.spawn(&mut command)?;
    let task = run_fixture::pid_in(pid_file, START).ok_or("the task did not start")?;
    // The line before it starts is written before the process: give the run a moment to be
    // in its wait loop.
    std::thread::sleep(Duration::from_millis(500));
    Ok((guard, task))
}

#[test]
fn ctrl_c_ends_an_interactive_task_that_does_not_catch_it() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\nscript = \"echo $$ > shell.pid; exec sleep 60\"\n";
    let repo = RunRepo::new("ia-int", contract, &["a"])?;
    let pid_file = repo.project_file("a", "shell.pid");
    let (mut guard, task) = start(&repo, &["run", "shell", "--no-cache"], &pid_file)?;
    ctrl_c(guard.pid().ok_or("no pid")?)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 130, "{stdout}{stderr}");
    assert!(stdout.contains("interrupted packages/a#shell"), "{stdout}");
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "{task} remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn ctrl_c_ends_an_interactive_task_that_catches_it_and_it_gets_the_signal_once() -> Test {
    if !has_git() {
        return Ok(());
    }
    // The task logs each signal it gets and cleans up for half a second after SIGINT: the run
    // sends it nothing more in that time.
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\nscript = \"trap 'echo int >> ../../sigs.log; sleep 0.5; exit 7' INT; trap 'echo term >> ../../sigs.log' TERM; echo $$ > shell.pid; while :; do sleep 0.1; done\"\n";
    let repo = RunRepo::new("ia-catch", contract, &["a"])?;
    let pid_file = repo.project_file("a", "shell.pid");
    let (mut guard, task) = start(&repo, &["run", "shell", "--no-cache"], &pid_file)?;
    ctrl_c(guard.pid().ok_or("no pid")?)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 130, "{stdout}{stderr}");
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "{task} remains"
    );
    let log = fs::read_to_string(repo.dir.join("sigs.log")).unwrap_or_default();
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        ["int"],
        "the task got a signal besides the Ctrl-C of the terminal while it cleaned up: {log}"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_second_ctrl_c_kills_an_interactive_task_that_ignores_both_signals() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\nscript = \"trap '' INT TERM; echo $$ > shell.pid; while :; do sleep 0.1; done\"\n";
    let repo = RunRepo::new("ia-kill", contract, &["a"])?;
    let pid_file = repo.project_file("a", "shell.pid");
    let (mut guard, task) = start(&repo, &["run", "shell", "--no-cache"], &pid_file)?;
    let run = guard.pid().ok_or("no pid")?;
    ctrl_c(run)?;
    // The task ignores the first one: it runs on, and the run waits for it.
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        run_fixture::alive(task),
        "the task stopped on the first Ctrl-C"
    );
    assert!(guard.running(), "the run did not wait for the task");
    ctrl_c(run)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 130, "{stdout}{stderr}");
    assert!(stderr.contains("killing"), "{stderr}");
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "{task} remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_sigterm_to_the_run_alone_reaches_the_task_after_the_grace() -> Test {
    if !has_git() {
        return Ok(());
    }
    // Nothing sent the task a signal (the terminal did not): after the grace the run asks.
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\nscript = \"echo $$ > shell.pid; while :; do sleep 0.1; done\"\n";
    let repo = RunRepo::new("ia-term", contract, &["a"])?;
    let pid_file = repo.project_file("a", "shell.pid");
    let (mut guard, task) = start(
        &repo,
        &["run", "shell", "--no-cache", "--kill-grace", "500ms"],
        &pid_file,
    )?;
    let run = i32::try_from(guard.pid().ok_or("no pid")?)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(run, rustix::process::Signal::TERM)?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "{task} remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn a_timeout_asks_an_interactive_task_by_its_pid_then_kills_it_after_the_grace() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.shell]\nfor = \"*\"\ninteractive = true\ntimeout = \"1s\"\nscript = \"trap '' INT TERM; echo $$ > shell.pid; while :; do sleep 0.1; done\"\n";
    let repo = RunRepo::new("ia-timeout", contract, &["a"])?;
    let pid_file = repo.project_file("a", "shell.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    let mut command = repo.command(
        &["run", "shell", "--no-cache", "--kill-grace", "500ms"],
        &[],
    );
    command.process_group(0);
    guard.spawn(&mut command)?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert!(stdout.contains("timed out   packages/a#shell"), "{stdout}");
    // What Codebase said while the task had the terminal comes after it.
    assert!(
        stderr.contains("timed out after 1s: terminating"),
        "{stderr}"
    );
    assert!(
        stderr.contains("still running 500ms after the termination request: killing"),
        "{stderr}"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn an_interactive_and_persistent_task_ends_the_run_when_it_ends() -> Test {
    if !has_git() {
        return Ok(());
    }
    // Held by its name, and it ends by itself (the user quit it): the run ends, passed.
    let contract = "schema = 1\n\n[tasks.dev]\nfor = \"*\"\ninteractive = true\npersistent = true\nscript = \"echo $$ > dev.pid; sleep 1; echo quit\"\n";
    let repo = RunRepo::new("ia-held-ends", contract, &["a"])?;
    let pid_file = repo.project_file("a", "dev.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "dev", "--no-cache"], &[]))?;
    let output = guard.finish(EXIT)?;
    let (stdout, stderr) = (out(&output), err(&output));
    assert_eq!(code(&output), 0, "{stdout}{stderr}");
    assert!(stdout.starts_with("quit\n"), "{stdout:?}");
    assert!(!stderr.contains("CBK-0686"), "{stderr}");
    assert!(stdout.contains("ok          packages/a#dev"), "{stdout}");
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

#[test]
fn an_interactive_and_persistent_task_runs_until_ctrl_c() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.dev]\nfor = \"*\"\ninteractive = true\npersistent = true\nscript = \"echo $$ > dev.pid; exec sleep 60\"\n";
    let repo = RunRepo::new("ia-held-int", contract, &["a"])?;
    let pid_file = repo.project_file("a", "dev.pid");
    let (mut guard, task) = start(&repo, &["run", "dev", "--no-cache"], &pid_file)?;
    std::thread::sleep(Duration::from_millis(1000));
    assert!(guard.running(), "the run ended while the task ran");
    ctrl_c(guard.pid().ok_or("no pid")?)?;
    let output = guard.finish(EXIT)?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    assert!(
        run_fixture::gone(task, Duration::from_secs(10)),
        "{task} remains"
    );
    assert_eq!(guard.remaining(), Vec::<u32>::new());
    Ok(())
}

fn doc(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs")
            .join(name),
    )?)
}

/// The code of this mission is described once in `docs/run.md`, in the range CBK-0690 to
/// CBK-0694, and the three documents say that `interactive` is acted on.
#[test]
fn the_docs_describe_the_code_and_say_interactive_is_acted_on() -> Test {
    let run = doc("run.md")?;
    let described = run
        .lines()
        .filter(|line| line.starts_with("- CBK-0690: "))
        .count();
    assert_eq!(described, 1, "CBK-0690 is described {described} times");
    for code in ["CBK-0691", "CBK-0692", "CBK-0693", "CBK-0694"] {
        assert!(
            !run.lines().any(|l| l.starts_with(&format!("- {code}: "))),
            "{code} is not used"
        );
    }
    assert!(run.contains("### Interactive tasks"), "no section");
    let section = run
        .split("### Interactive tasks")
        .nth(1)
        .unwrap_or_default();
    for needed in [
        "terminal",
        "exit 130",
        "foreground",
        "never cached",
        "pseudo-terminal",
    ] {
        assert!(
            section.contains(needed),
            "docs/run.md does not say `{needed}`"
        );
    }
    assert!(
        !run.contains("no `interactive`"),
        "docs/run.md still lists `interactive` as not run"
    );
    let cache = doc("cache.md")?;
    assert!(
        cache
            .lines()
            .any(|l| l.contains("interactive = true") && l.contains("uncacheable")),
        "docs/cache.md has no row for an interactive task"
    );
    let plan = doc("plan.md")?;
    assert!(
        !plan.contains("`interactive` is carried and checked, not acted on yet"),
        "docs/plan.md says interactive is not acted on"
    );
    assert!(plan.contains("`interactive`") && plan.contains("CBK-0690"));
    Ok(())
}
