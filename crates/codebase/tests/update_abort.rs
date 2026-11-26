//! Milestone J2 acceptance check (MIS-0015): an update can be undone exactly.
//!
//! After the conflicting update of `support::pending`, after a partial resolution and after a
//! `--continue` that failed on a finding, `--abort` puts the tree back: `git status
//! --porcelain` is empty and every file has the bytes it had before `update`. The state of the
//! same update is the same file every time, on every system.

mod support;

use std::fs;

use support::pending::{
    RESOLVED_TOOLS, conflicting_repository, expect_text, normalised_state, state_of,
    stop_on_conflicts, update_flag,
};
use support::update::{Snapshot, snapshot};
use support::{Scratch, Test, code, codebase, err, out, sha256};

fn assert_back(dir: &std::path::Path, before: &Snapshot) -> Test {
    let after = snapshot(dir)?;
    assert_eq!(after.1, "", "git status --porcelain is empty");
    assert_eq!(
        after.0.keys().collect::<Vec<_>>(),
        before.0.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &before.0 {
        assert_eq!(
            after.0.get(path).map(|bytes| sha256(bytes)),
            Some(sha256(bytes)),
            "the hash of {path}"
        );
    }
    assert_eq!(&after, before);
    assert!(!dir.join(".codebase/update").exists());
    Ok(())
}

#[test]
fn abort_after_the_conflicting_update_restores_everything() -> Test {
    let scratch = Scratch::new("abort-plain")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = snapshot(&dir)?;
    assert_eq!(before.1, "");

    stop_on_conflicts(&dir)?;
    assert_ne!(snapshot(&dir)?, before, "the update wrote files");

    let output = update_flag(&dir, &["--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_back(&dir, &before)
}

#[test]
fn abort_after_a_partial_resolution_restores_everything() -> Test {
    let scratch = Scratch::new("abort-partial")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = snapshot(&dir)?;
    stop_on_conflicts(&dir)?;

    // One conflict half resolved, the other file edited, a sidecar-like file deleted.
    let policy = fs::read_to_string(dir.join("POLICY.md"))?;
    fs::write(dir.join("POLICY.md"), policy.replace("<<<<<<< yours\n", ""))?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    fs::remove_file(dir.join("SUPPORT.md"))?;

    let output = update_flag(&dir, &["--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_back(&dir, &before)
}

#[test]
fn abort_after_a_continue_that_failed_on_a_finding_restores_everything() -> Test {
    let scratch = Scratch::new("abort-finding")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = snapshot(&dir)?;
    stop_on_conflicts(&dir)?;

    // No marker is left, but POLICY.md lost its title: `--continue` moves the repository to the
    // new version, runs `check`, and keeps the state.
    fs::write(dir.join("POLICY.md"), "Review all changes twice.\n")?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    let output = update_flag(&dir, &["--continue"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(out(&output).contains("policy-title"), "{}", out(&output));
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    assert!(
        contract.contains("@v1.1.0"),
        "extends was written: {contract}"
    );
    assert!(dir.join(".codebase/update/state.json").exists());

    let output = update_flag(&dir, &["--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_back(&dir, &before)
}

#[test]
fn abort_deletes_the_sidecars_of_the_rej_style() -> Test {
    let scratch = Scratch::new("abort-rej")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = snapshot(&dir)?;
    let output = support::pending::update_to_v11(&dir, &["--defaults", "--conflict=rej"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(dir.join("POLICY.md.rej").exists());
    let sidecars = state_of(&dir)?;
    assert_eq!(
        sidecars
            .get("sidecars")
            .and_then(|s| s.as_array())
            .map(Vec::len),
        Some(1)
    );

    // A `.rej` that is still there stops `--continue`.
    let output = update_flag(&dir, &["--continue"])?;
    assert_eq!(code(&output), 1);
    assert!(err(&output).contains("POLICY.md.rej"), "{}", err(&output));

    let output = update_flag(&dir, &["--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(!dir.join("POLICY.md.rej").exists());
    assert_back(&dir, &before)
}

#[test]
fn without_a_pending_update_continue_and_abort_exit_1() -> Test {
    let scratch = Scratch::new("abort-none")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = snapshot(&dir)?;
    for flag in ["--continue", "--abort"] {
        let output = update_flag(&dir, &[flag])?;
        assert_eq!(code(&output), 1, "{flag}: {}", out(&output));
        assert!(
            err(&output).contains("No update in progress."),
            "{flag}: {}",
            err(&output)
        );
    }
    assert_eq!(snapshot(&dir)?, before, "nothing changes");
    Ok(())
}

#[test]
fn the_flags_exclude_each_other() -> Test {
    let scratch = Scratch::new("abort-flags")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    for args in [
        vec!["update", "--continue", "--abort"],
        vec!["update", "--status", "--abort"],
        vec!["update", "--continue", "--defaults"],
        vec!["update", "--json"],
    ] {
        let output = codebase(&dir, &args)?;
        assert_eq!(code(&output), 2, "{args:?}");
    }
    Ok(())
}

#[test]
fn the_state_is_the_same_file_every_time() -> Test {
    let mut texts = Vec::new();
    for name in ["state-one", "state-two"] {
        let scratch = Scratch::new(name)?;
        let (dir, repo) = conflicting_repository(&scratch)?;
        stop_on_conflicts(&dir)?;
        let text = normalised_state(&dir, &repo)?;
        // LF only, no clock, no user name, no absolute path of the machine.
        assert!(!text.contains('\r'));
        assert!(!text.contains(&*scratch.0.to_string_lossy()), "{text}");
        texts.push(text);
    }
    assert_eq!(texts.first(), texts.get(1), "two runs, the same state");
    assert_eq!(
        texts.first().map(String::as_str),
        Some(expect_text("state.json")?.as_str())
    );
    Ok(())
}
