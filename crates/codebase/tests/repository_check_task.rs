//! The `check` task of `codebase.toml` (project `kind:repository`): the repository's own checks,
//! the script that `codebase run check` runs on Codebase itself (clippy and the workspace's tests
//! with rustup's `cargo`), with `/target/**` as its only output.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_check_task_of_the_repository() -> Test {
    let text = fs::read_to_string(root().join("codebase.toml"))?;
    let contract: toml::Table = toml::from_str(&text)?;
    let task = contract
        .get("tasks")
        .and_then(|tasks| tasks.get("check"))
        .ok_or("no [tasks.check]")?;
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
