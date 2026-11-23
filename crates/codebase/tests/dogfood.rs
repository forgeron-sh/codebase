//! Milestone J3 acceptance check (MIS-0007): Codebase certifies itself. This repository's own
//! `codebase.toml` extends the official layers from the tree, `codebase.lock` pins them, and
//! `codebase check` exits 0 at the repository root. CI runs the same command.
//!
//! Running `extends` for real is part of the check: a layer rule that is violated must show up
//! in the result, and a layer that no longer matches the lock must stop the run.

mod support;

use std::fs;
use std::path::Path;

use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root, tree};

#[test]
fn check_at_the_repository_root_exits_zero() -> Test {
    // The model reads the files git lists: a clean tree is what CI has.
    let output = codebase(&repo_root(), &["check"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let stdout = out(&output);
    assert!(
        !stdout.contains("`extends` is not resolved"),
        "the layers are resolved, not skipped:\n{stdout}"
    );
    Ok(())
}

#[test]
fn the_contract_extends_the_layers_of_the_tree_and_the_lock_pins_them() -> Test {
    let text = fs::read_to_string(repo_root().join("codebase.toml"))?;
    let table: toml::Table = text.parse()?;
    let extends: Vec<&str> = table
        .get("extends")
        .and_then(toml::Value::as_array)
        .ok_or("extends")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    // The repository has no TypeScript project, so `ts` is not extended (design/11 section 11).
    assert_eq!(extends, ["path:layers/base", "path:layers/rust"]);

    let lock: toml::Table = fs::read_to_string(repo_root().join("codebase.lock"))?.parse()?;
    let layers = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("[[layer]]")?;
    let sources: Vec<&str> = layers
        .iter()
        .filter_map(|l| l.get("source").and_then(toml::Value::as_str))
        .collect();
    assert_eq!(sources, ["path:layers/base", "path:layers/rust"]);
    for layer in layers {
        let tree = layer
            .get("tree")
            .and_then(toml::Value::as_str)
            .unwrap_or("");
        assert!(
            tree.starts_with("sha256:"),
            "the tree of {layer:?} is a hash"
        );
        let source = layer
            .get("source")
            .and_then(toml::Value::as_str)
            .unwrap_or("");
        assert!(
            !source.starts_with("path:/") && !source.contains('\\'),
            "the lock holds no path of this machine: {source}"
        );
    }
    Ok(())
}

#[test]
fn the_waivers_of_the_repository_name_an_owner_a_reason_and_an_expiry() -> Test {
    let text = fs::read_to_string(repo_root().join("codebase.toml"))?;
    let table: toml::Table = text.parse()?;
    for waiver in table
        .get("waiver")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        for key in ["rule", "owner", "reason", "expires"] {
            assert!(
                waiver.get(key).is_some(),
                "a waiver has `{key}`: {waiver:?}"
            );
        }
    }
    Ok(())
}

/// A small repository that extends the layers of this one, committed, with a lock.
fn scratch_repository(name: &str) -> Result<Scratch, Box<dyn std::error::Error>> {
    let scratch = Scratch::new(name)?;
    for (path, bytes) in tree(&repo_root().join("layers"))? {
        let target = scratch.0.join("layers").join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, bytes)?;
    }
    fs::write(
        scratch.0.join("codebase.toml"),
        "schema = 1\nextends = [\"path:layers/base\"]\n",
    )?;
    fs::write(
        scratch.0.join("package.json"),
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\"\n}\n",
    )?;
    fs::write(scratch.0.join("CLAUDE.md"), "# Claude\n\nRead AGENTS.md.\n")?;
    Ok(scratch)
}

fn lock(dir: &Path) -> Test {
    let output = codebase(dir, &["lock"])?;
    assert_eq!(code(&output), 0, "lock: {}", err(&output));
    assert!(dir.join("codebase.lock").is_file());
    Ok(())
}

#[test]
fn the_rules_of_an_extended_layer_are_enforced() -> Test {
    let scratch = scratch_repository("extends-enforced")?;
    lock(&scratch.0)?;
    init_repository(&scratch.0)?;
    let check = codebase(&scratch.0, &["check", "--strict"])?;
    let stdout = out(&check);
    assert_eq!(code(&check), 1, "warnings fail with --strict:\n{stdout}");
    assert!(stdout.contains("claude-md-is-alias"), "{stdout}");
    assert!(stdout.contains("repository-files"), "{stdout}");
    let plain = codebase(&scratch.0, &["check"])?;
    assert_eq!(code(&plain), 0, "new rules are warnings:\n{}", out(&plain));
    Ok(())
}

#[test]
fn a_layer_that_changed_since_the_lock_stops_the_run() -> Test {
    let scratch = scratch_repository("extends-moved")?;
    lock(&scratch.0)?;
    init_repository(&scratch.0)?;
    let file = scratch
        .0
        .join("layers/base/rules/claude-md-is-alias/rule.toml");
    let text = fs::read_to_string(&file)?;
    fs::write(&file, format!("{text}\n# edited after the lock\n"))?;
    git(&scratch.0, &["add", "-A"])?;
    let check = codebase(&scratch.0, &["check"])?;
    assert_eq!(code(&check), 2, "{}{}", out(&check), err(&check));
    assert!(
        err(&check).contains("codebase lock"),
        "the message tells how to fix it:\n{}",
        err(&check)
    );
    Ok(())
}

#[test]
fn a_layer_missing_from_the_lock_stops_the_run() -> Test {
    let scratch = scratch_repository("extends-unlocked")?;
    init_repository(&scratch.0)?;
    let check = codebase(&scratch.0, &["check"])?;
    assert_eq!(code(&check), 2, "{}{}", out(&check), err(&check));
    assert!(err(&check).contains("codebase lock"), "{}", err(&check));
    Ok(())
}

#[test]
fn ci_runs_the_same_command_and_installs_gitleaks_on_three_systems()
-> Result<(), Box<dyn std::error::Error>> {
    let ci = fs::read_to_string(repo_root().join(".github/workflows/ci.yml"))?;
    assert!(
        ci.contains("cargo run -p codebase --locked -- check"),
        "CI runs `codebase check` built from the same commit"
    );
    assert!(
        ci.contains("gitleaks"),
        "CI installs gitleaks for the delegate rule"
    );
    for system in ["ubuntu", "macos", "windows"] {
        assert!(ci.contains(system), "{system} is in the CI matrix");
    }
    Ok(())
}
