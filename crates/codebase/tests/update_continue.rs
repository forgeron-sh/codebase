//! Milestone J1 acceptance check (MIS-0015): a conflicting update can be finished, and only
//! correctly.
//!
//! The repository is the one of MIS-0012 at v1.0.0 (`tests/fixtures/update/cli/`), with a
//! `README.md` and two committed local edits that conflict with v1.1.0: a managed file
//! (`POLICY.md`) and a patch key (`tools.toml`, `tools.fmt.indent`). `update` stops on them and
//! writes `.codebase/update/state.json`; `--continue` is what says the update is finished.

mod support;

use std::fs;
use std::path::Path;

use serde_json::Value;
use support::pending::{
    RESOLVED_POLICY, RESOLVED_TOOLS, conflicting_repository, expect_text, schema, state_of,
    stop_on_conflicts, update_flag, update_to_v11,
};
use support::update::{TODAY, fresh_at};
use support::{Scratch, Test, code, codebase, err, git, out, tree};

fn status_json(dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let output = update_flag(dir, &["--status", "--json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    Ok(out(&output))
}

fn allowed(dir: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let status: Value = serde_json::from_str(&status_json(dir)?)?;
    Ok(status
        .get("allowed")
        .and_then(Value::as_array)
        .ok_or("allowed")?
        .iter()
        .filter_map(|path| path.as_str().map(str::to_owned))
        .collect())
}

#[test]
fn the_state_is_written_when_conflicts_remain() -> Test {
    let scratch = Scratch::new("continue-state")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    let before = tree(&dir)?;

    let output = update_to_v11(&dir, &["--defaults"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    // The summary ends with how to go on and how to undo (design/04 section 5.3).
    assert!(
        out(&output).ends_with(
            "\n2 conflicts.\nResolve the conflicts, then run `codebase update --continue`. Undo everything: `codebase update --abort`.\nHand off to an agent: `codebase update --handoff`.\n"
        ),
        "{}",
        out(&output)
    );

    let state = state_of(&dir)?;
    let validator = jsonschema::validator_for(&schema("codebase-update-state-1.json")?)?;
    assert!(validator.is_valid(&state), "state.json fits its schema");
    assert_eq!(
        state.get("schema").and_then(Value::as_str),
        Some("codebase-update-state/1")
    );
    let conflicts: Vec<&str> = state
        .get("conflicts")
        .and_then(Value::as_array)
        .ok_or("conflicts")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(conflicts, ["POLICY.md", "tools.toml"]);
    assert_eq!(state.get("allowed"), state.get("conflicts"));

    // The state is not part of the repository: git ignores it, and the bookkeeping files are
    // still the ones of v1.0.0.
    assert_eq!(
        git(&dir, &["status", "--porcelain", "--untracked-files=all"])?
            .lines()
            .filter(|line| line.contains(".codebase/update"))
            .count(),
        0
    );
    let after = tree(&dir)?;
    for path in ["codebase.toml", "codebase.lock", ".codebase/answers.toml"] {
        assert_eq!(after.get(path), before.get(path), "{path} must not change");
    }

    // The schema is not vacuous.
    let mut wrong = state.clone();
    wrong["schema"] = Value::String("codebase-update-state/2".to_owned());
    assert!(!validator.is_valid(&wrong), "the schema name is checked");
    let mut wrong = state;
    wrong["unknown"] = Value::Bool(true);
    assert!(!validator.is_valid(&wrong), "unknown keys are refused");
    Ok(())
}

#[test]
fn while_an_update_is_pending_update_refuses() -> Test {
    let scratch = Scratch::new("continue-refuse")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;
    let before = tree(&dir)?;

    let output = update_to_v11(&dir, &["--defaults"])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    let text = err(&output);
    for flag in ["--continue", "--abort", "--status"] {
        assert!(text.contains(flag), "{text}");
    }
    assert_eq!(tree(&dir)?, before, "nothing changes");
    Ok(())
}

#[test]
fn continue_finishes_only_a_resolved_and_untouched_update() -> Test {
    let scratch = Scratch::new("continue-flow")?;
    let (dir, repo) = conflicting_repository(&scratch)?;
    let fresh = tree(&fresh_at(&scratch, &repo, "v1.1.0")?)?;
    stop_on_conflicts(&dir)?;

    // Before anything is resolved: the status says so.
    assert_eq!(status_json(&dir)?, expect_text("status-pending.json")?);

    // A marker left: refused, and the message names the file and the line.
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("POLICY.md:5"), "{}", err(&output));
    assert!(err(&output).contains("POLICY.md:7"), "{}", err(&output));
    assert!(err(&output).contains("POLICY.md:11"), "{}", err(&output));
    assert!(dir.join(".codebase/update/state.json").exists());

    // The managed file is resolved, but README.md is edited too: refused, naming README.md.
    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    fs::write(
        dir.join("README.md"),
        "# demo\n\nan edit outside the update\n",
    )?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("README.md"), "{}", err(&output));
    assert!(!err(&output).contains("POLICY.md:"), "{}", err(&output));
    assert!(dir.join(".codebase/update/state.json").exists());

    // An untracked file that is not ignored is refused too.
    git(&dir, &["checkout", "--", "README.md"])?;
    fs::write(dir.join("scratch.txt"), "not part of the update\n")?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("scratch.txt"), "{}", err(&output));
    fs::remove_file(dir.join("scratch.txt"))?;

    // A file the update wrote, edited outside what it allows: refused.
    let agents = fs::read_to_string(dir.join("AGENTS.md"))?;
    fs::write(dir.join("AGENTS.md"), format!("{agents}one more line\n"))?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stdout: {}", out(&output));
    assert!(err(&output).contains("AGENTS.md"), "{}", err(&output));
    fs::write(dir.join("AGENTS.md"), agents)?;

    // README.md is back, both conflicts are resolved: the update is finished.
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(
        out(&output).ends_with("✓ updated to base 1.1.0, kit 1.1.0 · codebase check: conform\n"),
        "{}",
        out(&output)
    );
    assert!(!dir.join(".codebase/update").exists());

    let after = tree(&dir)?;
    assert_eq!(after.get("codebase.lock"), fresh.get("codebase.lock"));
    assert_eq!(
        after.get(".codebase/answers.toml"),
        fresh.get(".codebase/answers.toml")
    );
    let contract = String::from_utf8(after.get("codebase.toml").cloned().ok_or("toml")?)?;
    assert_eq!(contract.matches("@v1.1.0").count(), 2, "{contract}");
    assert_eq!(contract.matches("@v1.0.0").count(), 0, "{contract}");
    assert_eq!(
        after.get("POLICY.md").map(Vec::as_slice),
        Some(RESOLVED_POLICY.as_bytes())
    );
    assert!(after.contains_key("SUPPORT.md"));
    let check = codebase(&dir, &["check", "--today", TODAY])?;
    assert_eq!(code(&check), 0, "{}{}", out(&check), err(&check));

    // And nothing is pending any more.
    assert_eq!(status_json(&dir)?, expect_text("status-none.json")?);
    Ok(())
}

#[test]
fn a_resolution_that_breaks_a_rule_is_not_finished() -> Test {
    let scratch = Scratch::new("continue-rule")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;

    // The markers are gone, but POLICY.md lost its title: the rule `policy-title` of the layer
    // base 1.1.0 says so.
    fs::write(dir.join("POLICY.md"), "Review all changes twice.\n")?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(out(&output).contains("policy-title"), "{}", out(&output));
    assert!(out(&output).contains("POLICY.md"), "{}", out(&output));
    assert!(dir.join(".codebase/update/state.json").exists());
    assert!(
        allowed(&dir)?.contains(&"POLICY.md".to_owned()),
        "the finding's path is allowed"
    );

    // Fixing it finishes the update.
    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(!dir.join(".codebase/update").exists());
    Ok(())
}

#[test]
fn a_heading_underline_is_not_a_marker() -> Test {
    let scratch = Scratch::new("continue-underline")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;
    stop_on_conflicts(&dir)?;

    // `=======` under a Markdown heading, outside any marker pair.
    let resolved =
        "# Policy of demo\n\nTeam\n=======\n\nStrict mode: True\n\nReview all changes twice.\n";
    fs::write(dir.join("POLICY.md"), resolved)?;
    fs::write(dir.join("tools.toml"), RESOLVED_TOOLS)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_eq!(fs::read_to_string(dir.join("POLICY.md"))?, resolved);
    Ok(())
}

#[test]
fn the_committed_schemas_are_the_generated_ones() -> Test {
    for (file, generated, how) in [
        (
            "codebase-update-state-1.json",
            codebase_update::state_schema(),
            "state",
        ),
        (
            "codebase-update-status-1.json",
            codebase_update::status_schema(),
            "status",
        ),
    ] {
        // Git may check the file out with CRLF line endings on Windows.
        let committed = fs::read_to_string(support::repo_root().join("schema").join(file))?
            .replace("\r\n", "\n");
        assert_eq!(
            committed, generated,
            "schema/{file} is out of date: regenerate it with `cargo run -p codebase-update \
             --example generate-update-schemas {how} > schema/{file}`"
        );
    }
    Ok(())
}

#[test]
fn status_says_what_is_left() -> Test {
    let scratch = Scratch::new("continue-status")?;
    let (dir, _repo) = conflicting_repository(&scratch)?;

    // No update in progress.
    let output = update_flag(&dir, &["--status"])?;
    assert_eq!(code(&output), 0);
    assert_eq!(out(&output), "No update in progress.\n");
    assert_eq!(status_json(&dir)?, expect_text("status-none.json")?);
    let validator = jsonschema::validator_for(&schema("codebase-update-status-1.json")?)?;
    let none: Value = serde_json::from_str(&status_json(&dir)?)?;
    assert!(validator.is_valid(&none));

    stop_on_conflicts(&dir)?;
    let before = tree(&dir)?;
    let output = update_flag(&dir, &["--status"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = out(&output);
    assert!(text.contains("base 1.0.0 → 1.1.0"), "{text}");
    assert!(text.contains("POLICY.md"), "{text}");
    assert!(text.contains("lines 5-11"), "{text}");
    assert!(text.contains("tools.toml"), "{text}");
    assert!(text.contains("codebase update --continue"), "{text}");
    let pending: Value = serde_json::from_str(&status_json(&dir)?)?;
    assert!(validator.is_valid(&pending));
    assert_eq!(pending.get("pending"), Some(&Value::Bool(true)));

    // Resolving the markers shrinks the list; the command writes nothing.
    fs::write(dir.join("POLICY.md"), RESOLVED_POLICY)?;
    let status: Value = serde_json::from_str(&status_json(&dir)?)?;
    let left: Vec<&str> = status
        .get("conflicts")
        .and_then(Value::as_array)
        .ok_or("conflicts")?
        .iter()
        .filter_map(|c| c.get("path").and_then(Value::as_str))
        .collect();
    assert_eq!(left, ["tools.toml"]);
    let mut expected = before;
    expected.insert("POLICY.md".to_owned(), RESOLVED_POLICY.as_bytes().to_vec());
    assert_eq!(tree(&dir)?, expected, "--status is read-only");
    Ok(())
}
