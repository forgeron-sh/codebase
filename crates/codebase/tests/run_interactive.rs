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

use run_fixture::{RunRepo, Test, code, err, has_git, out};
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
