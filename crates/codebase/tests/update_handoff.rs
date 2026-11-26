//! Milestone J2 acceptance check (MIS-0016): `codebase update --handoff` writes the brief of an
//! agent and the three versions of every conflict.
//!
//! The repository is the one of MIS-0015 (`tests/fixtures/update/cli/` at v1.0.0, two local
//! edits that conflict with v1.1.0: the managed `POLICY.md` and the patch key
//! `tools.fmt.indent` of `tools.toml`). The layer `base` 1.1.0 has a `CHANGELOG.md`
//! (`tests/fixtures/update/pending/`), the layer `kit` has none.

mod support;

use std::fs;
use std::path::Path;

use codebase_update::{State, guide};
use support::pending::{
    RESOLVED_POLICY, RESOLVED_TOOLS, conflicting_repository, state_of, stop_on_conflicts,
    update_to_v11,
};
use support::update::{TODAY, edit_and_commit, fresh_at, repository_at_v1, repository_at_v1_with};
use support::{Scratch, Test, code, codebase, err, git, out, repo_root, tree};

const HANDOFF_LINE: &str = "Wrote .codebase/update/GUIDE.md: give it to your agent.\n";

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

fn handoff(dir: &Path) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    codebase(dir, &["update", "--handoff"])
}

fn read(dir: &Path, path: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(dir.join(path))?)
}

fn guide_of_state(dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let state = State::parse(&read(dir, ".codebase/update/state.json")?)?;
    Ok(guide(&state))
}

/// The lines of the first fenced block after the line `heading`.
fn block_after(text: &str, heading: &str) -> Vec<String> {
    let mut block = Vec::new();
    let mut inside = false;
    for line in text.lines().skip_while(|line| *line != heading) {
        if line.starts_with("```") {
            if inside {
                break;
            }
            inside = true;
        } else if inside {
            block.push(line.to_owned());
        }
    }
    block
}

#[test]
fn the_stop_of_an_update_points_to_the_handoff() -> Test {
    let scratch = Scratch::new("handoff-hint")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let output = update_to_v11(&dir, &["--defaults"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        out(&output).ends_with("\nHand off to an agent: `codebase update --handoff`.\n"),
        "{}",
        out(&output)
    );
    // The stop writes no guide by itself: the handoff is asked for.
    assert!(!dir.join(".codebase/update/GUIDE.md").exists());
    Ok(())
}

#[test]
fn handoff_writes_the_guide_and_the_three_versions() -> Test {
    let scratch = Scratch::new("handoff-files")?;
    let (dir, repo) = conflicting_repository(&scratch)?;
    let committed_policy = fs::read(dir.join("POLICY.md"))?;
    let committed_tools = fs::read(dir.join("tools.toml"))?;
    let v10 = tree(&fresh_at(&scratch, &repo, "v1.0.0")?)?;
    let v11 = tree(&fresh_at(&scratch, &repo, "v1.1.0")?)?;
    stop_on_conflicts(&dir)?;

    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), HANDOFF_LINE);

    // The guide is the function of the state.
    let text = read(&dir, ".codebase/update/GUIDE.md")?;
    assert_eq!(text, guide_of_state(&dir)?);
    assert_eq!(
        text.lines().next(),
        Some("<!-- codebase-update-guide/1 -->")
    );
    assert_eq!(
        block_after(&text, "## Files to edit"),
        ["POLICY.md", "tools.toml"]
    );
    // What the guide says of the layers: the changelog of `base`, none for `kit`.
    for needed in [
        "`base 1.0.0 → 1.1.0`, `kit 1.0.0 → 1.1.0`",
        "### `POLICY.md`",
        "### `tools.toml`",
        "Changelog of the layer `base`, 1.0.0 → 1.1.0:",
        "## [1.1.0]",
        "The layer `kit` has no changelog.",
        "`tools.fmt.indent`: yours `3`, upstream `4`",
        "lines 5-11 of `POLICY.md`",
        "-Review every change.",
        "+Review all changes.",
    ] {
        assert!(text.contains(needed), "{needed}\n{text}");
    }
    assert!(
        !text.contains("## 1.0.0"),
        "the section of the old version is not part of the excerpt"
    );

    // The three versions: the v1.0.0 render, the committed file, the v1.1.0 render.
    let conflicts = |path: &str, side: &str| {
        fs::read(dir.join(".codebase/update/conflicts").join(path).join(side))
    };
    for (path, committed) in [
        ("POLICY.md", &committed_policy),
        ("tools.toml", &committed_tools),
    ] {
        assert_eq!(
            Some(&conflicts(path, "base")?),
            v10.get(path),
            "{path} base"
        );
        assert_eq!(&conflicts(path, "yours")?, committed, "{path} yours");
        assert_eq!(
            Some(&conflicts(path, "upstream")?),
            v11.get(path),
            "{path} upstream"
        );
    }

    // A second hand-off gives the same bytes, also after the files were edited in the tree: the
    // three versions are those of the start of the update.
    let before = tree(&dir)?;
    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), HANDOFF_LINE);
    let mut after = tree(&dir)?;
    after.insert(
        "POLICY.md".to_owned(),
        before.get("POLICY.md").cloned().ok_or("POLICY.md")?,
    );
    assert_eq!(after, before, "idempotent");
    assert_eq!(
        &conflicts("POLICY.md", "yours")?,
        &committed_policy,
        "yours is still the committed file"
    );

    // Nothing of the machine is in what the hand-off wrote (the state keeps the sources of the
    // layers as the user wrote them, which here name the temporary policy repository).
    let machine = scratch.0.to_string_lossy().into_owned();
    for (name, bytes) in &after {
        if name.starts_with(".codebase/update/") && name != ".codebase/update/state.json" {
            let content = String::from_utf8_lossy(bytes);
            assert!(!content.contains(&machine), "{name} names the machine");
            assert!(!content.contains('\r'), "{name} has a carriage return");
        }
    }

    // Git ignores everything in `.codebase/update/`.
    let status = git(&dir, &["status", "--porcelain", "--untracked-files=all"])?;
    assert!(
        !status.lines().any(|line| line.contains(".codebase/update")),
        "{status}"
    );
    Ok(())
}

#[test]
fn handoff_rewrites_conflicts_from_the_state() -> Test {
    let scratch = Scratch::new("handoff-stale")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let yours = dir.join(".codebase/update/conflicts/POLICY.md/yours");
    let original = fs::read(&yours)?;
    fs::write(&yours, "an agent wrote here\n")?;
    fs::create_dir_all(dir.join(".codebase/update/conflicts/other"))?;
    fs::write(dir.join(".codebase/update/conflicts/other/base"), "stale\n")?;
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(fs::read(&yours)?, original, "rewritten from the state");
    assert!(!dir.join(".codebase/update/conflicts/other").exists());
    Ok(())
}

#[test]
fn without_a_pending_update_handoff_exits_1() -> Test {
    let scratch = Scratch::new("handoff-none")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(
        err(&output).contains("No update in progress."),
        "{}",
        err(&output)
    );
    assert!(!dir.join(".codebase").join("update").exists());
    Ok(())
}

#[test]
fn handoff_does_not_go_with_another_action() -> Test {
    let scratch = Scratch::new("handoff-flags")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;
    for other in [
        "--continue",
        "--abort",
        "--status",
        "--dry-run",
        "--defaults",
    ] {
        let output = codebase(&dir, &["update", "--handoff", other])?;
        assert_eq!(code(&output), 2, "{other}: {}", err(&output));
    }
    assert!(dir.join(".codebase/update/state.json").exists());
    Ok(())
}

#[test]
fn after_a_failed_continue_the_guide_lists_the_findings() -> Test {
    let scratch = Scratch::new("handoff-findings")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;
    // The markers are gone but POLICY.md lost its title: the rule `policy-title` of the layer
    // base 1.1.0 fails.
    fs::write(dir.join("POLICY.md"), "Review all changes twice.\n")?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));

    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = read(&dir, ".codebase/update/GUIDE.md")?;
    assert_eq!(text, guide_of_state(&dir)?);
    for needed in ["## Findings to fix", "policy-title", "`POLICY.md"] {
        assert!(text.contains(needed), "{needed}\n{text}");
    }
    let state = state_of(&dir)?;
    let allowed: Vec<String> = state
        .get("allowed")
        .and_then(serde_json::Value::as_array)
        .ok_or("allowed")?
        .iter()
        .filter_map(|path| path.as_str().map(str::to_owned))
        .collect();
    assert_eq!(block_after(&text, "## Files to edit"), allowed);

    // The agent fixes it and finishes.
    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(!dir.join(".codebase/update").exists());
    Ok(())
}

#[test]
fn a_side_that_does_not_exist_is_absent() -> Test {
    // v2.0.0 does not generate `OLD.md` any more; it was edited here: upstream removed it.
    let scratch = Scratch::new("handoff-removed")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    edit_and_commit(&dir, "OLD.md", "Old file.", "Old file, edited.")?;
    let output = codebase(&dir, &V2)?;
    assert_eq!(
        code(&output),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));

    let base = dir.join(".codebase/update/conflicts/OLD.md");
    assert!(base.join("base").is_file());
    assert_eq!(
        fs::read_to_string(base.join("yours"))?,
        "Old file, edited.\n"
    );
    assert!(!base.join("upstream").exists(), "upstream removed the file");
    let text = read(&dir, ".codebase/update/GUIDE.md")?;
    assert!(
        text.contains("- upstream (the new render): absent, upstream removed the file"),
        "{text}"
    );
    assert!(text.contains("edited here, removed upstream"), "{text}");
    Ok(())
}

#[test]
fn a_migration_that_ran_is_in_the_state_and_the_guide() -> Test {
    // The `before` migration of the fixture moves `OLD.md` to `docs/OLD.md`; edited here, the
    // moved file conflicts with what v2.0.0 generates there, and has no base.
    let scratch = Scratch::new("handoff-migration")?;
    let (dir, _repo) = repository_at_v1_with(&scratch, Some("migrations/ok"))?;
    edit_and_commit(&dir, "OLD.md", "Old file.", "Old file, edited.")?;
    let output = codebase(&dir, &V2)?;
    assert_eq!(
        code(&output),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let output = handoff(&dir)?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));

    let state = read(&dir, ".codebase/update/state.json")?;
    assert!(state.contains("\"OLD.md moved to docs/OLD.md\""), "{state}");
    let text = read(&dir, ".codebase/update/GUIDE.md")?;
    assert_eq!(text, guide_of_state(&dir)?);
    assert!(text.contains("## Migrations that ran"), "{text}");
    assert!(text.contains("OLD.md moved to docs/OLD.md"), "{text}");
    assert!(text.contains("### `docs/OLD.md`"), "{text}");
    assert!(
        dir.join(".codebase/update/conflicts/docs/OLD.md/yours")
            .is_file()
    );
    assert!(
        !dir.join(".codebase/update/conflicts/docs/OLD.md/base")
            .exists()
    );
    // The migrated paths are allowed, and the guide lists exactly the allowed paths.
    let listed = block_after(&text, "## Files to edit");
    assert!(listed.contains(&"docs/OLD.md".to_owned()), "{listed:?}");
    assert!(listed.contains(&"OLD.md".to_owned()), "{listed:?}");
    Ok(())
}

#[test]
fn the_layers_and_the_repository_keep_the_update_directory_out_of_git() -> Test {
    // The `base` layer's `.gitignore` says so; a repository made from it never commits the
    // state, the guide or the versions.
    let text = fs::read_to_string(repo_root().join("layers/base/files/.gitignore"))?;
    assert!(
        text.lines().any(|line| line == ".codebase/update/"),
        "{text}"
    );
    Ok(())
}
