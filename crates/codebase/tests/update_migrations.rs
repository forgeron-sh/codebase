//! Milestone J2 acceptance check (MIS-0013): `codebase update` runs the migrations of the
//! layers in their phases.
//!
//! The policy is the git policy of MIS-0012 (tags v1.0.0, v1.1.0, v2.0.0) whose v2.0.0 gets the
//! files of `tests/fixtures/update/migrations/<overlay>/`: a `before` migration that moves the
//! managed `OLD.md` to `docs/OLD.md` (where v2.0.0 now generates it), an `after` migration that
//! sets a key of `codebase.toml`, and two that must not run (`from` excludes 1.0.0, and a
//! version newer than the target). The expected listing is
//! `tests/expect/update/migrations.txt`, written by hand from the fixtures.

mod support;

use std::fs;

use support::update::{
    TODAY, edit_and_commit, expect, fresh_at, repository_at_v1_with, snapshot, stage_all,
};
use support::{Scratch, Test, code, codebase, err, git, out};

const V2: [&str; 9] = [
    "update",
    "--to",
    "base@v2.0.0",
    "--to",
    "kit@v2.0.0",
    "--defaults",
    "--today",
    TODAY,
    "--conflict=markers",
];

fn update(
    dir: &std::path::Path,
    extra: &[&str],
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let mut args: Vec<&str> = V2.to_vec();
    args.extend(extra);
    codebase(dir, &args)
}

#[test]
fn migrations_run_in_their_phases_and_the_update_checks_out() -> Test {
    let scratch = Scratch::new("update-migrations")?;
    let (dir, repo) = repository_at_v1_with(&scratch, Some("migrations/ok"))?;
    let before = snapshot(&dir)?;
    assert!(before.0.contains_key("OLD.md"));
    let fresh = fresh_at(&scratch, &repo, "v2.0.0")?;

    let output = update(&dir, &[])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_eq!(out(&output), expect("migrations.txt")?);

    let after = snapshot(&dir)?.0;
    // The `before` migration moved the managed file; the merge found it where v2.0.0 puts it.
    assert!(!after.contains_key("OLD.md"), "the file left its old path");
    let fresh_tree = support::tree(&fresh)?;
    assert_eq!(
        after.get("docs/OLD.md"),
        fresh_tree.get("docs/OLD.md"),
        "the file is at its new path with the content of the layer"
    );
    // The `after` migration set the key of the contract, once the references were rewritten.
    let contract = String::from_utf8(after.get("codebase.toml").cloned().ok_or("toml")?)?;
    let old_contract = String::from_utf8(before.0.get("codebase.toml").cloned().ok_or("toml")?)?;
    assert!(
        contract.ends_with("\n[policy]\nwaiver_max_days = 60\n"),
        "{contract}"
    );
    assert_eq!(
        contract.replace("\n[policy]\nwaiver_max_days = 60\n", ""),
        old_contract.replace("@v1.0.0", "@v2.0.0"),
        "the rest of the contract is as it was, with the new references"
    );
    // The two migrations that must not run did not.
    assert!(after.contains_key("NOTES.md"), "`from` excludes 1.0.0");
    assert!(
        after.contains_key("AGENTS.md"),
        "v2.1.0 is newer than v2.0.0"
    );
    // The lock and the answers describe v2.0.0 and know the new path of the file.
    let answers = String::from_utf8(
        after
            .get(".codebase/answers.toml")
            .cloned()
            .ok_or("answers")?,
    )?;
    assert!(answers.contains("\"docs/OLD.md\" = \"sha256:"), "{answers}");
    assert!(!answers.contains("\"OLD.md\" ="), "{answers}");

    let check = codebase(&dir, &["check", "--today", TODAY])?;
    assert_eq!(code(&check), 0, "{}{}", out(&check), err(&check));
    // Nothing is left to migrate: the repository is at its targets.
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: update"])?;
    let again = update(&dir, &[])?;
    assert_eq!(code(&again), 0, "{}{}", out(&again), err(&again));
    assert!(out(&again).starts_with("Up to date: "), "{}", out(&again));
    Ok(())
}

#[test]
fn the_dry_run_prints_the_migrated_lines_and_writes_nothing() -> Test {
    let scratch = Scratch::new("update-migrations-dry")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/ok"))?;
    let before = snapshot(&dir)?;

    let scratch_real = Scratch::new("update-migrations-dry-real")?;
    let (other, _) = repository_at_v1_with(&scratch_real, Some("migrations/ok"))?;
    let real = update(&other, &[])?;
    let output = update(&dir, &["--dry-run"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let migrated = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| line.starts_with("migrated "))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(migrated(&out(&output)).len(), 2, "{}", out(&output));
    assert_eq!(migrated(&out(&output)), migrated(&out(&real)));
    let text = out(&output);
    assert!(
        text.contains("Dry run: no conflict, nothing written.\n"),
        "{text}"
    );
    // The diff shows the move and the key.
    assert!(text.contains("--- a/OLD.md\n+++ /dev/null\n"), "{text}");
    assert!(
        text.contains("--- /dev/null\n+++ b/docs/OLD.md\n"),
        "{text}"
    );
    assert!(text.contains("+waiver_max_days = 60\n"), "{text}");
    assert_eq!(snapshot(&dir)?, before, "nothing written");
    Ok(())
}

#[test]
fn a_migration_that_cannot_apply_stops_the_update_before_anything_is_written() -> Test {
    let scratch = Scratch::new("update-migrations-broken")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/broken"))?;
    let before = snapshot(&dir)?;
    for extra in [&[][..], &["--dry-run"][..]] {
        let output = update(&dir, extra)?;
        assert_eq!(code(&output), 1, "stdout: {}", out(&output));
        let message = err(&output);
        assert!(message.contains("CBK-0426"), "{message}");
        assert!(
            message.contains("migrations/v2.0.0/broken.toml"),
            "{message}"
        );
        assert!(message.contains("step 2"), "{message}");
        assert!(message.contains("NOTES.md"), "{message}");
        assert_eq!(snapshot(&dir)?, before, "{extra:?}: the tree is unchanged");
    }
    Ok(())
}

#[test]
fn a_command_step_is_refused_whatever_the_contract_says() -> Test {
    let scratch = Scratch::new("update-migrations-command")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/command"))?;
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    assert!(!contract.contains("[trust]"));
    let before = snapshot(&dir)?;
    let output = update(&dir, &[])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    let message = err(&output);
    assert!(message.contains("CBK-0425"), "{message}");
    assert!(
        message.contains("migrations/v2.0.0/run-something.toml"),
        "{message}"
    );
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

#[test]
fn a_moved_managed_file_edited_locally_is_a_conflict_at_its_new_path() -> Test {
    // The old render has the file at its old path only, so at the new path the merge has no
    // base: a local edit meets the layer's text as an addition on both sides. A migration step
    // is applied as written, without a special case (MIS-0013).
    let scratch = Scratch::new("update-migrations-edited")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/ok"))?;
    edit_and_commit(&dir, "OLD.md", "Old file.", "Old file, edited.")?;
    let before = snapshot(&dir)?;
    let output = update(&dir, &[])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    let text = out(&output);
    assert!(text.contains("conflict  docs/OLD.md ("), "{text}");
    assert!(
        text.contains("migrated  OLD.md moved to docs/OLD.md"),
        "{text}"
    );
    let after = snapshot(&dir)?.0;
    assert!(!after.contains_key("OLD.md"));
    let moved = String::from_utf8(after.get("docs/OLD.md").cloned().ok_or("moved file")?)?;
    assert!(moved.contains("<<<<<<< yours"), "{moved}");
    assert!(moved.contains("Old file, edited."), "{moved}");
    for kept in ["codebase.toml", "codebase.lock", ".codebase/answers.toml"] {
        let new = after.get(kept);
        let old = before.0.get(kept);
        if kept == "codebase.toml" {
            // The `after` migration ran on the merged result; the references are still v1.0.0.
            let text = String::from_utf8(new.cloned().ok_or("toml")?)?;
            assert!(text.contains("@v1.0.0"), "{text}");
        } else {
            assert_eq!(new, old, "{kept} still describes the old version");
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_migration_does_not_follow_a_symbolic_link_out_of_the_repository() -> Test {
    // `docs` is a link to a directory outside the repository; the migration moves a file to
    // `docs/OLD.md`. It must not write there.
    let scratch = Scratch::new("update-migrations-link")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/ok"))?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    std::os::unix::fs::symlink(&outside, dir.join("docs"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: a link"])?;
    let before = snapshot(&dir)?;

    let output = update(&dir, &[])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    let message = err(&output);
    assert!(message.contains("CBK-0426"), "{message}");
    assert!(message.contains("symbolic link"), "{message}");
    assert_eq!(
        fs::read_dir(&outside)?.count(),
        0,
        "nothing was written outside"
    );
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}
