//! More checks of `codebase update` (MIS-0012), added with the code: the refusals, the exit
//! codes of an invalid lock and of an unknown layer, and `--conflict=ours`. The policy and the
//! repository are the ones of `update_cli.rs`.

mod support;

use std::fs;

use support::update::{TODAY, edit_and_commit, repository_at_v1, snapshot};
use support::{Scratch, Test, code, codebase, err, git, out};

#[test]
fn a_layer_the_lock_does_not_have_is_refused() -> Test {
    let scratch = Scratch::new("update-unknown")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let before = snapshot(&dir)?;
    let output = codebase(&dir, &["update", "--to", "nope@v1.1.0", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0416"), "{}", err(&output));
    assert!(err(&output).contains("base, kit"), "{}", err(&output));
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

#[test]
fn a_tag_the_layer_does_not_have_is_refused() -> Test {
    let scratch = Scratch::new("update-no-tag")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let before = snapshot(&dir)?;
    let output = codebase(&dir, &["update", "--to", "base@v9.9.9", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("v9.9.9"), "{}", err(&output));
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

#[test]
fn a_directory_that_is_not_a_git_work_tree_is_refused() -> Test {
    let scratch = Scratch::new("update-no-git")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    fs::remove_dir_all(dir.join(".git"))?;
    // A repository above the scratch directory would be found otherwise: this one is alone.
    let output = codebase(&dir, &["update", "--defaults", "--today", TODAY])?;
    let text = err(&output);
    if text.contains("CBK-0415") {
        assert_eq!(code(&output), 1, "{text}");
    } else {
        // The temporary directory is inside some other work tree: the check needs none.
        assert!(text.contains("CBK-0414"), "{text}");
    }
    Ok(())
}

#[test]
fn a_missing_lock_is_an_invalid_input() -> Test {
    let scratch = Scratch::new("update-no-lock")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    git(&dir, &["rm", "-q", "codebase.lock"])?;
    git(&dir, &["commit", "-q", "-m", "chore: drop the lock"])?;
    let output = codebase(&dir, &["update", "--defaults", "--today", TODAY])?;
    assert_eq!(code(&output), 2, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0411"), "{}", err(&output));
    Ok(())
}

#[test]
fn conflict_ours_keeps_yours_and_finishes() -> Test {
    let scratch = Scratch::new("update-ours")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    edit_and_commit(
        &dir,
        "POLICY.md",
        "Review every change.",
        "Review all changes.",
    )?;
    let before = snapshot(&dir)?.0;
    let output = codebase(
        &dir,
        &[
            "update",
            "--to",
            "base@v1.1.0",
            "--to",
            "kit@v1.1.0",
            "--defaults",
            "--conflict=ours",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        out(&output).contains("resolved  POLICY.md (both changed line 5, kept yours)\n"),
        "{}",
        out(&output)
    );
    let after = snapshot(&dir)?.0;
    assert_eq!(after.get("POLICY.md"), before.get("POLICY.md"));
    let lock = String::from_utf8(after.get("codebase.lock").cloned().ok_or("lock")?)?;
    assert!(lock.contains("tag = \"v1.1.0\""), "{lock}");
    Ok(())
}

#[test]
fn a_second_update_after_a_finished_one_is_up_to_date() -> Test {
    let scratch = Scratch::new("update-twice")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let to = [
        "update",
        "--to",
        "base@v1.1.0",
        "--to",
        "kit@v1.1.0",
        "--defaults",
        "--today",
        TODAY,
    ];
    let first = codebase(&dir, &to)?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "chore: update"])?;
    let second = codebase(&dir, &to)?;
    assert_eq!(code(&second), 0, "{}", err(&second));
    assert_eq!(out(&second), "Up to date: base 1.1.0, kit 1.1.0.\n");
    Ok(())
}
