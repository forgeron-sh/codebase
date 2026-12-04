//! The `suite` task of `codebase.toml` (project `kind:repository`): the repository's own checks,
//! the script that `codebase run suite` runs on Codebase itself (clippy and the workspace's tests
//! with rustup's `cargo`), with `/target/**` as its only output. Since MIS-0053 the name `check`
//! belongs to a workflow (a task and a workflow cannot share a name): `codebase run check` runs
//! `codebase:check` and `suite`, and a gate that needs both.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_suite_task_of_the_repository() -> Test {
    let text = fs::read_to_string(root().join("codebase.toml"))?;
    let contract: toml::Table = toml::from_str(&text)?;
    let task = contract
        .get("tasks")
        .and_then(|tasks| tasks.get("suite"))
        .ok_or("no [tasks.suite]")?;
    assert_eq!(
        task.get("for").and_then(toml::Value::as_str),
        Some("kind:repository")
    );
    let outputs: Vec<&str> = task
        .get("outputs")
        .and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    assert_eq!(outputs, ["/target/**"]);
    let script = task
        .get("script")
        .and_then(toml::Value::as_str)
        .ok_or("no script")?;
    for needed in [
        "clippy --workspace --all-targets --locked -- -D warnings",
        "nextest run --workspace --locked",
        "${CARGO_HOME:-$HOME/.cargo}/bin/cargo",
    ] {
        assert!(script.contains(needed), "{needed}");
    }
    Ok(())
}

#[test]
fn the_check_workflow_of_the_repository_has_a_gate() -> Test {
    let text = fs::read_to_string(root().join("codebase.toml"))?;
    let contract: toml::Table = toml::from_str(&text)?;
    assert!(
        contract
            .get("tasks")
            .and_then(|tasks| tasks.get("check"))
            .is_none(),
        "a task named check would shadow the workflow"
    );
    let steps = contract
        .get("workflows")
        .and_then(|workflows| workflows.get("check"))
        .and_then(|check| check.get("steps"))
        .and_then(toml::Value::as_array)
        .ok_or("no [workflows.check]")?;
    let strings: Vec<&str> = steps.iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(strings, ["codebase:check", "suite"]);
    let gate = steps
        .iter()
        .find_map(toml::Value::as_table)
        .ok_or("no gate")?;
    assert_eq!(gate.get("id").and_then(toml::Value::as_str), Some("checks"));
    let needs: Vec<&str> = gate
        .get("needs")
        .and_then(toml::Value::as_array)
        .ok_or("needs")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(needs, ["codebase:check", "suite"]);
    Ok(())
}
