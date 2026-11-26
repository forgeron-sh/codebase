//! Shared by the checks of a pending update (MIS-0015): a repository at v1.0.0 with two local
//! edits that conflict with v1.1.0, the update that stops on them, and the state it leaves.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;

use super::update::{TODAY, edit_and_commit, repository_at_v1, stage_all};
use super::{Scratch, Test, code, codebase, err, git, out, repo_root};

type Error = Box<dyn std::error::Error>;

/// `codebase update --to base@v1.1.0 --to kit@v1.1.0 --today <TODAY> <extra>`.
pub fn update_to_v11(dir: &Path, extra: &[&str]) -> Result<Output, Error> {
    let mut args = vec![
        "update",
        "--to",
        "base@v1.1.0",
        "--to",
        "kit@v1.1.0",
        "--today",
        TODAY,
    ];
    args.extend(extra);
    codebase(dir, &args)
}

/// `codebase update <flag> --today <TODAY>`.
pub fn update_flag(dir: &Path, flags: &[&str]) -> Result<Output, Error> {
    let mut args = vec!["update"];
    args.extend(flags);
    args.extend(["--today", TODAY]);
    codebase(dir, &args)
}

/// Commits `path` with `text`.
pub fn commit_file(dir: &Path, path: &str, text: &str) -> Test {
    fs::write(dir.join(path), text)?;
    stage_all(dir)?;
    git(dir, &["commit", "-q", "-m", "chore: a local file"])?;
    Ok(())
}

/// A repository at v1.0.0 with a `README.md` and two committed local edits that conflict with
/// v1.1.0: the line of `POLICY.md` that v1.1.0 rewrites (a managed file) and the key
/// `tools.fmt.indent` of `tools.toml` (a patch). Returns it and the policy repository.
pub fn conflicting_repository(scratch: &Scratch) -> Result<(PathBuf, PathBuf), Error> {
    let (dir, repo) = repository_at_v1(scratch)?;
    commit_file(&dir, "README.md", "# demo\n")?;
    edit_and_commit(
        &dir,
        "POLICY.md",
        "Review every change.",
        "Review all changes.",
    )?;
    edit_and_commit(&dir, "tools.toml", "indent = 2", "indent = 3")?;
    Ok((dir, repo))
}

/// `POLICY.md` as a person resolves the conflict: both sides kept, no marker.
pub const RESOLVED_POLICY: &str =
    "# Policy of demo\n\nStrict mode: True\n\nTeam: platform\n\nReview all changes twice.\n";

/// `tools.toml` as a person resolves the key conflict.
pub const RESOLVED_TOOLS: &str = "[tools.fmt]\nindent = 4\n";

/// The conflicting update of [`conflicting_repository`], which must stop on two conflicts.
pub fn stop_on_conflicts(dir: &Path) -> Test {
    let output = update_to_v11(dir, &["--defaults"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        out(&output).contains("\n2 conflicts.\n"),
        "{}",
        out(&output)
    );
    Ok(())
}

/// The state file of a pending update.
pub fn state_of(dir: &Path) -> Result<Value, Error> {
    let text = fs::read_to_string(dir.join(".codebase/update/state.json"))?;
    Ok(serde_json::from_str(&text)?)
}

fn replace_in(value: &mut Value, needles: &[String]) {
    match value {
        Value::String(text) => {
            for needle in needles {
                *text = text.replace(needle.as_str(), "<policy>");
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| replace_in(v, needles)),
        Value::Object(map) => map.values_mut().for_each(|v| replace_in(v, needles)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The state with the machine-dependent parts replaced: the policy repository by `<policy>`
/// (as a path, and as TOML escapes it) and the start commit by `<start>`, after checking that
/// it is the commit `HEAD` pointed to. The commit depends on the lock, which holds the path.
pub fn normalised_state(dir: &Path, policy: &Path, value: &Value) -> Result<String, Error> {
    let mut value = value.clone();
    assert_eq!(
        value.get("start").and_then(Value::as_str),
        Some(git(dir, &["rev-parse", "HEAD"])?.as_str()),
        "`start` is the commit HEAD pointed to"
    );
    if let Some(start) = value.get_mut("start") {
        *start = Value::String("<start>".to_owned());
    }
    let path = policy.to_string_lossy().into_owned();
    replace_in(&mut value, &[path.replace('\\', "\\\\"), path]);
    Ok(serde_json::to_string_pretty(&value)? + "\n")
}

/// The committed JSON Schema `schema/<name>`.
pub fn schema(name: &str) -> Result<Value, Error> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema").join(name),
    )?)?)
}

/// The text of a file of `tests/expect/update/`, with LF line ends.
pub fn expect_text(name: &str) -> Result<String, Error> {
    Ok(
        fs::read_to_string(repo_root().join("tests/expect/update").join(name))?
            .replace("\r\n", "\n"),
    )
}
