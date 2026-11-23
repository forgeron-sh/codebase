//! Milestone J2 acceptance check (MIS-0012): `codebase update --dry-run` writes nothing.
//!
//! The repository is at v1.0.0 with one committed local edit (the title of `POLICY.md`, which
//! merges cleanly with what v1.1.0 changes). The expected output is
//! `tests/expect/update/dry-run.txt`: the per-path lines, then the unified diff of every file
//! the update would write, which was also compared with `git diff --no-index` run by hand.

mod support;

use support::update::{TODAY, edit_and_commit, expect, repository_at_v1, snapshot};
use support::{Scratch, Test, code, codebase, err, out};

#[test]
fn the_dry_run_prints_the_plan_and_the_diffs_and_writes_nothing() -> Test {
    let scratch = Scratch::new("update-dry-run")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    edit_and_commit(
        &dir,
        "POLICY.md",
        "# Policy of demo",
        "# Our policy of demo",
    )?;
    let before = snapshot(&dir)?;
    assert_eq!(before.1, "", "the tree is clean");

    let output = codebase(
        &dir,
        &[
            "update",
            "--dry-run",
            "--defaults",
            "--to",
            "base@v1.1.0",
            "--to",
            "kit@v1.1.0",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expect("dry-run.txt")?);
    assert_eq!(
        snapshot(&dir)?,
        before,
        "nothing written, nothing left behind"
    );
    Ok(())
}

#[test]
fn the_dry_run_exits_one_when_the_real_run_would_conflict() -> Test {
    let scratch = Scratch::new("update-dry-run-conflict")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    edit_and_commit(
        &dir,
        "POLICY.md",
        "Review every change.",
        "Review all changes.",
    )?;
    let before = snapshot(&dir)?;
    let output = codebase(
        &dir,
        &[
            "update",
            "--dry-run",
            "--defaults",
            "--to",
            "base@v1.1.0",
            "--to",
            "kit@v1.1.0",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        out(&output).contains("conflict  POLICY.md (both changed lines 5-11)\n"),
        "{}",
        out(&output)
    );
    assert!(
        out(&output).contains("Dry run: 1 conflict, nothing written.\n"),
        "{}",
        out(&output)
    );
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}
