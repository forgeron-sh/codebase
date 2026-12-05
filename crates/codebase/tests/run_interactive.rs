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
use std::process::Stdio;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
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
