//! Milestone J1 acceptance check (MIS-0012): `codebase update` works and is safe.
//!
//! The policy is a git repository the test creates, tagged v1.0.0, v1.1.0 and v2.0.0
//! (`tests/fixtures/update/cli/`). The repository of the developer is made at v1.0.0, with a
//! project added, and committed. The expected listings are in `tests/expect/update/`, written
//! by hand from the fixtures: the markers and the rejected hunks were also compared with
//! `git merge-file` and `git diff --no-index` run by hand, not produced by the command.

mod support;

use std::fs;

use support::update::{TODAY, edit_and_commit, expect, fresh_at, repository_at_v1, snapshot};
use support::{Scratch, Test, code, codebase, codebase_with_input, err, git, out, parse_toml};

const V11: [&str; 4] = ["update", "--to", "base@v1.1.0", "--to"];

fn to_v11(extra: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = V11.iter().map(|s| (*s).to_owned()).collect();
    args.push("kit@v1.1.0".to_owned());
    args.extend(["--today".to_owned(), TODAY.to_owned()]);
    args.extend(extra.iter().map(|s| (*s).to_owned()));
    args
}

fn run(
    dir: &std::path::Path,
    args: &[String],
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    codebase(dir, &refs)
}

#[test]
fn a_clean_update_equals_a_fresh_new_at_the_target() -> Test {
    let scratch = Scratch::new("update-clean")?;
    let (dir, repo) = repository_at_v1(&scratch)?;
    let before = snapshot(&dir)?;
    let fresh = fresh_at(&scratch, &repo, "v1.1.0")?;

    let output = run(&dir, &to_v11(&["--defaults"]))?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expect("clean.txt")?);

    let after = snapshot(&dir)?.0;
    let fresh_tree = support::tree(&fresh)?;
    let lock = parse_toml(&String::from_utf8(
        after.get("codebase.lock").cloned().ok_or("lock")?,
    )?)?;
    let files = lock
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or("files")?;
    for (path, entry) in files {
        let ownership = entry
            .get("ownership")
            .and_then(toml::Value::as_str)
            .ok_or("ownership")?;
        if ownership == "seeded" {
            if path != "codebase.toml" {
                assert_eq!(
                    after.get(path),
                    before.0.get(path),
                    "seeded {path} is yours"
                );
            }
        } else {
            assert_eq!(after.get(path), fresh_tree.get(path), "{ownership} {path}");
        }
    }
    assert_eq!(
        after.get("tools/lint/README.md"),
        before.0.get("tools/lint/README.md")
    );
    assert!(after.contains_key("SUPPORT.md"), "the new file is created");

    // The lock pins the v1.1.0 commits and trees, the answers hold the new default and the
    // hashes of the v1.1.0 render: what `new` writes at v1.1.0, byte for byte.
    assert_eq!(after.get("codebase.lock"), fresh_tree.get("codebase.lock"));
    assert_eq!(
        after.get(".codebase/answers.toml"),
        fresh_tree.get(".codebase/answers.toml")
    );
    let answers = String::from_utf8(
        after
            .get(".codebase/answers.toml")
            .cloned()
            .ok_or("answers")?,
    )?;
    assert!(answers.contains("team = \"platform\""), "{answers}");
    let commit = git(&repo, &["rev-parse", "v1.1.0^{commit}"])?;
    let base_tree = git(&repo, &["rev-parse", "v1.1.0:layers/base"])?;
    let text = String::from_utf8(after.get("codebase.lock").cloned().ok_or("lock")?)?;
    assert!(text.contains(&format!("commit = \"{commit}\"")), "{text}");
    assert!(text.contains(&format!("tree = \"{base_tree}\"")), "{text}");

    // `extends` names @v1.1.0, nothing else of codebase.toml changed.
    let old_contract = String::from_utf8(before.0.get("codebase.toml").cloned().ok_or("toml")?)?;
    let new_contract = String::from_utf8(after.get("codebase.toml").cloned().ok_or("toml")?)?;
    assert_eq!(new_contract, old_contract.replace("@v1.0.0", "@v1.1.0"));
    assert_eq!(new_contract.matches("@v1.1.0").count(), 2);

    let check = codebase(&dir, &["check", "--today", TODAY])?;
    assert_eq!(code(&check), 0, "{}{}", out(&check), err(&check));
    Ok(())
}

#[test]
fn a_dirty_tree_is_refused_and_nothing_changes() -> Test {
    let scratch = Scratch::new("update-dirty")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;

    // A tracked file with a change.
    let policy = fs::read_to_string(dir.join("POLICY.md"))?;
    fs::write(dir.join("POLICY.md"), format!("{policy}one more line\n"))?;
    let before = snapshot(&dir)?;
    let output = run(&dir, &to_v11(&["--defaults"]))?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0414"), "{}", err(&output));
    assert!(err(&output).contains("commit or stash"), "{}", err(&output));
    assert_eq!(snapshot(&dir)?, before);

    // An untracked file that is not ignored.
    fs::write(dir.join("POLICY.md"), policy)?;
    fs::write(dir.join("scratch.txt"), "not committed\n")?;
    let before = snapshot(&dir)?;
    assert!(before.1.contains("scratch.txt"), "{}", before.1);
    let output = run(&dir, &to_v11(&["--defaults"]))?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("CBK-0414"), "{}", err(&output));
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

/// A committed local edit of the line that v1.1.0 rewrites.
fn conflicting(
    scratch: &Scratch,
) -> Result<(std::path::PathBuf, std::path::PathBuf), Box<dyn std::error::Error>> {
    let (dir, repo) = repository_at_v1(scratch)?;
    edit_and_commit(
        &dir,
        "POLICY.md",
        "Review every change.",
        "Review all changes.",
    )?;
    Ok((dir, repo))
}

const BOOKKEEPING: [&str; 3] = ["codebase.toml", "codebase.lock", ".codebase/answers.toml"];

#[test]
fn a_conflict_leaves_markers_and_the_bookkeeping_untouched() -> Test {
    let scratch = Scratch::new("update-conflict")?;
    let (dir, _repo) = conflicting(&scratch)?;
    let before = snapshot(&dir)?.0;

    let output = run(&dir, &to_v11(&["--defaults"]))?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    // The lines up to the count line are those of MIS-0012; MIS-0015 adds how to go on and
    // MIS-0016 how to hand the update to an agent.
    assert_eq!(
        out(&output),
        format!(
            "{}Resolve the conflicts, then run `codebase update --continue`. Undo everything: `codebase update --abort`.\nHand off to an agent: `codebase update --handoff`.\n",
            expect("conflict.txt")?
        )
    );

    let after = snapshot(&dir)?.0;
    assert_eq!(
        String::from_utf8(after.get("POLICY.md").cloned().ok_or("POLICY.md")?)?,
        expect("conflict-markers.md")?
    );
    for path in BOOKKEEPING {
        assert_eq!(after.get(path), before.get(path), "{path} must not change");
    }
    // The other files are written all the same.
    assert!(after.contains_key("SUPPORT.md"));
    assert!(
        String::from_utf8_lossy(after.get("AGENTS.md").ok_or("AGENTS.md")?)
            .contains("Use the kit carefully.")
    );
    // The repository still describes v1.0.0: a second update has work to do, and the lock
    // still says v1.0.0.
    let lock = String::from_utf8(after.get("codebase.lock").cloned().ok_or("lock")?)?;
    assert!(lock.contains("tag = \"v1.0.0\""), "{lock}");
    Ok(())
}

#[test]
fn conflict_rej_keeps_yours_and_writes_the_rejected_hunks() -> Test {
    let scratch = Scratch::new("update-rej")?;
    let (dir, _repo) = conflicting(&scratch)?;
    let before = snapshot(&dir)?.0;

    let output = run(&dir, &to_v11(&["--defaults", "--conflict=rej"]))?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        out(&output).contains("conflict  POLICY.md ("),
        "{}",
        out(&output)
    );
    assert!(out(&output).contains("\n1 conflict.\n"), "{}", out(&output));
    let after = snapshot(&dir)?.0;
    assert_eq!(
        after.get("POLICY.md"),
        before.get("POLICY.md"),
        "yours is kept"
    );
    assert_eq!(
        String::from_utf8(after.get("POLICY.md.rej").cloned().ok_or("no .rej")?)?,
        expect("conflict.rej")?
    );
    for path in BOOKKEEPING {
        assert_eq!(after.get(path), before.get(path), "{path} must not change");
    }
    Ok(())
}

#[test]
fn conflict_theirs_takes_the_new_version_and_finishes() -> Test {
    let scratch = Scratch::new("update-theirs")?;
    let (dir, repo) = conflicting(&scratch)?;
    let fresh = support::tree(&fresh_at(&scratch, &repo, "v1.1.0")?)?;

    let output = run(&dir, &to_v11(&["--defaults", "--conflict=theirs"]))?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        out(&output).contains("\nUpdated, no conflict.\n"),
        "{}",
        out(&output)
    );
    let after = snapshot(&dir)?.0;
    assert_eq!(after.get("POLICY.md"), fresh.get("POLICY.md"));
    assert_eq!(after.get("codebase.lock"), fresh.get("codebase.lock"));
    assert!(!after.contains_key("POLICY.md.rej"));
    Ok(())
}

#[test]
fn a_repository_at_its_targets_is_up_to_date() -> Test {
    let scratch = Scratch::new("update-uptodate")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let before = snapshot(&dir)?;
    let output = run(
        &dir,
        &[
            "update".to_owned(),
            "--to".to_owned(),
            "base@v1.0.0".to_owned(),
            "--to".to_owned(),
            "kit@v1.0.0".to_owned(),
            "--today".to_owned(),
            TODAY.to_owned(),
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), "Up to date: base 1.0.0, kit 1.0.0.\n");
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

#[test]
fn without_a_terminal_a_question_with_no_default_is_an_error() -> Test {
    let scratch = Scratch::new("update-noterminal")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let before = snapshot(&dir)?;
    // v2.0.0 asks `reviewer`, which has no default; the test's standard input is a pipe.
    let output = codebase_with_input(&dir, &["update", "--today", TODAY], "")?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    let text = err(&output);
    assert!(text.contains("reviewer"), "{text}");
    assert!(text.contains("--answers"), "{text}");
    assert!(text.contains("--defaults"), "{text}");
    assert_eq!(snapshot(&dir)?, before);
    Ok(())
}

#[test]
fn update_without_to_goes_to_the_latest_version() -> Test {
    let scratch = Scratch::new("update-latest")?;
    let (dir, repo) = repository_at_v1(&scratch)?;
    fs::write(scratch.0.join("answers.toml"), "reviewer = \"alice\"\n")?;
    let answers = scratch.0.join("answers.toml");
    let output = codebase(
        &dir,
        &[
            "update",
            "--answers",
            &answers.to_string_lossy(),
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(
        out(&output).starts_with("Updating 2 layers: base 1.0.0 → 2.0.0, kit 1.0.0 → 2.0.0\n"),
        "{}",
        out(&output)
    );
    assert!(
        out(&output).contains("deleted   OLD.md (removed upstream, no local changes)\n"),
        "{}",
        out(&output)
    );
    assert!(
        out(&output).contains("created   tools/lint/CHANGELOG.md (new in kit 2.0.0)\n"),
        "{}",
        out(&output)
    );

    let after = snapshot(&dir)?.0;
    assert!(!after.contains_key("OLD.md"));
    assert!(after.contains_key("tools/lint/CHANGELOG.md"));
    let lock = parse_toml(&String::from_utf8(
        after.get("codebase.lock").cloned().ok_or("lock")?,
    )?)?;
    let commit = git(&repo, &["rev-parse", "v2.0.0^{commit}"])?;
    let layers = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("layers")?;
    assert_eq!(layers.len(), 2);
    for layer in layers {
        assert_eq!(
            layer.get("tag").and_then(toml::Value::as_str),
            Some("v2.0.0")
        );
        assert_eq!(
            layer.get("commit").and_then(toml::Value::as_str),
            Some(commit.as_str())
        );
        assert_eq!(
            layer.get("version").and_then(toml::Value::as_str),
            Some("2.0.0")
        );
    }
    let answers = parse_toml(&String::from_utf8(
        after
            .get(".codebase/answers.toml")
            .cloned()
            .ok_or("answers")?,
    )?)?;
    let table = answers
        .get("answers")
        .and_then(toml::Value::as_table)
        .ok_or("answers")?;
    assert_eq!(
        table.get("reviewer").and_then(toml::Value::as_str),
        Some("alice")
    );
    assert_eq!(
        table.get("team").and_then(toml::Value::as_str),
        Some("platform")
    );
    assert!(
        !table.contains_key("strict"),
        "a question the target no longer asks is dropped"
    );
    let toml = String::from_utf8(after.get("codebase.toml").cloned().ok_or("toml")?)?;
    assert_eq!(toml.matches("@v2.0.0").count(), 2, "{toml}");
    assert!(
        out(&output).ends_with("conform: 0 errors, 0 warnings, 0 infos · 0 rules\n"),
        "{}",
        out(&output)
    );
    Ok(())
}
