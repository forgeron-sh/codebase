//! Milestone J3 acceptance check (MIS-0019): an update carries the tools of `codebase.lock`.
//!
//! The repository is the one of `support::pending`: v1.0.0 with two local edits that conflict
//! with v1.1.0. Its lock is given the `[[tool]]` entries of `tests/expect/tools/lock-two-tools.toml`
//! and its contract the matching `[toolchain.tools]`; the update, the update that stops on
//! conflicts and then `--continue`, and the one that is `--abort`ed leave the entries byte for
//! byte as they were.

mod support;

use std::fs;
use std::path::Path;

use codebase_template::Lock;
use codebase_tools::{parse_lock, write_lock};
use support::pending::{
    RESOLVED_POLICY, RESOLVED_TOOLS, commit_file, conflicting_repository, stop_on_conflicts,
    update_flag, update_to_v11,
};
use support::update::{TODAY, snapshot};
use support::{Scratch, Test, code, codebase, err, git, out};

/// The `[[tool]]` blocks of the fixture, as the lock writes them.
fn tool_blocks() -> Result<String, Box<dyn std::error::Error>> {
    let text =
        fs::read_to_string(support::repo_root().join("tests/expect/tools/lock-two-tools.toml"))?
            .replace("\r\n", "\n");
    let tools = parse_lock(&text).map_err(|d| format!("{d:?}"))?;
    Ok(write_lock(&tools))
}

/// Gives the repository the tools: in the lock, and in the contract, committed.
fn with_tools(dir: &Path) -> Test {
    let text = fs::read_to_string(dir.join("codebase.lock"))?.replace("\r\n", "\n");
    let mut lock = Lock::parse(&text)?;
    lock.tools = parse_lock(&tool_blocks()?).map_err(|d| format!("{d:?}"))?;
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    fs::write(
        dir.join("codebase.toml"),
        format!("{contract}\n[toolchain.tools]\nacme-fmt = \"2.0.1\"\nacme-scan = \"1.4.2\"\n"),
    )?;
    commit_file(dir, "codebase.lock", &lock.to_toml())?;
    assert!(
        git(dir, &["status", "--porcelain"])?.is_empty(),
        "the repository is clean before the update"
    );
    Ok(())
}

/// The lock of the repository, and the tool part of it.
fn lock_of(dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(dir.join("codebase.lock"))?.replace("\r\n", "\n"))
}

#[test]
fn an_update_without_conflicts_keeps_the_tools() -> Test {
    let scratch = Scratch::new("tools-update")?;
    let (dir, _repo) = support::update::repository_at_v1(&scratch)?;
    with_tools(&dir)?;
    let before = lock_of(&dir)?;
    let blocks = tool_blocks()?;
    assert!(before.contains(&blocks), "the fixture lock holds the tools");

    let output = update_to_v11(&dir, &["--defaults"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let after = lock_of(&dir)?;
    assert_ne!(after, before, "the layers moved");
    assert!(after.contains(&blocks), "the tools are untouched:\n{after}");
    assert_eq!(Lock::parse(&after)?.tools, Lock::parse(&before)?.tools);
    Ok(())
}

#[test]
fn a_conflicting_update_and_then_continue_keep_the_tools() -> Test {
    let scratch = Scratch::new("tools-continue")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    with_tools(&dir)?;
    let blocks = tool_blocks()?;

    stop_on_conflicts(&dir)?;
    // The lock waits in the state until the update is finished: it is not touched yet.
    assert!(lock_of(&dir)?.contains(&blocks));

    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let after = lock_of(&dir)?;
    assert!(
        after.contains(&blocks),
        "the tools are untouched after --continue:\n{after}"
    );
    assert!(
        after.contains("v1.1.0") || after.contains("1.1.0"),
        "the layers moved:\n{after}"
    );
    Ok(())
}

#[test]
fn a_conflicting_update_and_then_abort_leave_the_lock_as_it_was() -> Test {
    let scratch = Scratch::new("tools-abort")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    with_tools(&dir)?;
    let before = snapshot(&dir)?;
    let lock_before = lock_of(&dir)?;

    stop_on_conflicts(&dir)?;
    let output = update_flag(&dir, &["--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));

    assert_eq!(snapshot(&dir)?, before, "the tree is what it was");
    assert_eq!(lock_of(&dir)?, lock_before);
    assert!(lock_of(&dir)?.contains(&tool_blocks()?));
    Ok(())
}
