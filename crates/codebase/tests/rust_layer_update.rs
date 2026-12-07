//! MIS-0053 J2: a repository made from the layers `rust` 1.2.0 and `base` 1.1.0 updates to the
//! tree's `rust` 1.3.0 (the workflow `check` is a graph with a gate, `clippy` and `test` lose
//! `outputs`) and the tree's `base`, 1.6.0 since MIS-0099 (`check.yml` has the permission
//! `checks: write` and the step that runs the workflow as checks, from 1.2.0, the step that
//! installs `codebase`, from 1.3.0, and the checkout pinned by its commit, from 1.4.0).
//!
//! The policy repository is built by the test: its `v1.2.0` is the layers of the tree with the
//! files of `tests/fixtures/update/rust-1.2.0/` and `base-1.1.0/` laid over them (their
//! `layer.toml` and the files that 1.3.0 and 1.2.0 changed), its `v1.3.0` the layers of the tree.
//! The tags name the policy, not a layer: `v1.2.0` holds `rust` 1.2.0 and `base` 1.1.0.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use support::update::{TODAY, stage_all};
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

const OLD: &str = "v1.2.0";
const NEW: &str = "v1.3.0";

fn copy_dir(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for tag in [OLD, NEW] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
            copy_dir(&repo_root().join(dir), &repo.join(dir))?;
        }
        if tag == OLD {
            for (layer, fixture) in [("rust", "rust-1.2.0"), ("base", "base-1.1.0")] {
                copy_dir(
                    &repo_root().join("tests/fixtures/update").join(fixture),
                    &repo.join("layers").join(layer),
                )?;
                let changelog = repo.join("layers").join(layer).join("CHANGELOG.md");
                if changelog.exists() {
                    fs::remove_file(changelog)?;
                }
            }
        }
        stage_all(&repo)?;
        git(&repo, &["commit", "-q", "-m", &format!("release {tag}")])?;
        git(&repo, &["tag", tag])?;
    }
    Ok(repo)
}

/// A repository made at [`OLD`] with one crate, committed.
fn demo_at_old(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = policy_repository(scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@{OLD}", repo.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let printed = format!("{}{}", out(&output), err(&output));
    assert!(
        printed.contains("base@1.1.0") && printed.contains("rust@1.2.0"),
        "{printed}"
    );
    let dir = work.join("demo");
    let output = codebase(&dir, &["add", "crate", "utils"])?;
    assert_eq!(code(&output), 0, "add: {}", err(&output));
    init_repository(&dir)?;
    Ok(dir)
}

fn update(dir: &Path) -> Result<std::process::Output, Box<dyn Error>> {
    codebase(
        dir,
        &[
            "update",
            "--to",
            &format!("base@{NEW}"),
            "--to",
            &format!("rust@{NEW}"),
            "--defaults",
            "--today",
            TODAY,
        ],
    )
}

fn contract(dir: &Path) -> Result<toml::Table, Box<dyn Error>> {
    Ok(fs::read_to_string(dir.join("codebase.toml"))?.parse::<toml::Table>()?)
}

fn steps(table: &toml::Table) -> Result<&Vec<toml::Value>, Box<dyn Error>> {
    Ok(table
        .get("workflows")
        .and_then(|w| w.get("check"))
        .and_then(|c| c.get("steps"))
        .and_then(toml::Value::as_array)
        .ok_or("workflows.check.steps")?)
}

fn has_outputs(table: &toml::Table, task: &str) -> bool {
    table
        .get("tasks")
        .and_then(|tasks| tasks.get(task))
        .and_then(|task| task.get("outputs"))
        .is_some()
}

fn conform(dir: &Path) -> Test {
    let output = codebase(dir, &["check", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "check: {}\n{}",
        out(&output),
        err(&output)
    );
    Ok(())
}

#[test]
fn the_tree_releases_rust_1_6_0_and_base_1_7_0_with_their_changelogs() -> Test {
    for (layer, version, says) in [
        ("rust", "1.6.0", "clippy"),
        ("base", "1.7.0", "`.codebase/engines/`"),
    ] {
        let manifest: toml::Table =
            fs::read_to_string(repo_root().join("layers").join(layer).join("layer.toml"))?
                .parse()?;
        assert_eq!(
            manifest.get("version").and_then(toml::Value::as_str),
            Some(version),
            "{layer}"
        );
        let changelog =
            fs::read_to_string(repo_root().join("layers").join(layer).join("CHANGELOG.md"))?;
        assert!(
            changelog.contains(&format!("\n## {version}\n")),
            "{layer}: {changelog}"
        );
        assert!(changelog.contains(says), "{layer} says {says}");
    }
    let base = fs::read_to_string(repo_root().join("layers/base/CHANGELOG.md"))?;
    assert!(base.contains("\n## 1.2.0\n"), "{base}");
    assert!(
        base.contains("checks: write"),
        "base 1.2.0 says checks: write"
    );
    Ok(())
}

#[test]
fn a_repository_of_rust_1_2_0_and_base_1_1_0_updates_cleanly_to_the_graph() -> Test {
    let scratch = Scratch::new("rust-graph-update")?;
    let dir = demo_at_old(&scratch)?;

    let before = contract(&dir)?;
    assert!(
        steps(&before)?.iter().all(toml::Value::is_str),
        "rust 1.2.0 wrote strings only"
    );
    assert!(has_outputs(&before, "clippy") && has_outputs(&before, "test"));
    let workflow = fs::read_to_string(dir.join(".github/workflows/check.yml"))?;
    assert!(
        !workflow.contains("checks: write") && !workflow.contains("codebase run"),
        "{workflow}"
    );

    let output = update(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(
        listing.contains("base 1.1.0 → 1.7.0") && listing.contains("rust 1.2.0 → 1.6.0"),
        "{listing}"
    );
    assert!(
        listing.contains("updated   .github/workflows/check.yml"),
        "{listing}"
    );
    assert!(
        listing.contains("merged    codebase.toml (local + upstream, no conflict)"),
        "{listing}"
    );
    assert!(!listing.contains("conflict  "), "{listing}");

    let after = contract(&dir)?;
    let list = steps(&after)?;
    assert_eq!(list.len(), 5, "{list:?}");
    let gate = list.last().and_then(toml::Value::as_table).ok_or("gate")?;
    assert_eq!(gate.get("id").and_then(toml::Value::as_str), Some("checks"));
    assert!(!has_outputs(&after, "clippy") && !has_outputs(&after, "test"));
    // 1.6.0: the kind `crate` requires `format` and `lint` (MIS-0103).
    let required: Vec<&str> = after["kinds"]["crate"]["requires_capabilities"]
        .as_array()
        .ok_or("requires_capabilities of the kind crate")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(required, ["format", "lint"]);
    let workflow = fs::read_to_string(dir.join(".github/workflows/check.yml"))?;
    let golden = fs::read_to_string(repo_root().join("tests/golden/ci/check-with-rust.yml"))?;
    assert_eq!(workflow.replace("\r\n", "\n"), golden.replace("\r\n", "\n"));
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    assert_eq!(
        lock.matches("version = \"1.6.0\"").count(),
        1,
        "rust 1.6.0: {lock}"
    );
    assert_eq!(
        lock.matches("version = \"1.7.0\"").count(),
        1,
        "base 1.7.0: {lock}"
    );
    assert!(!lock.contains("version = \"1.2.0\""), "{lock}");

    conform(&dir)?;
    let output = codebase(&dir, &["plan", "check"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(
        out(&output).contains("gate check/checks  needs codebase:check, fmt, clippy, test"),
        "{}",
        out(&output)
    );
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn an_owner_who_changed_the_workflow_keeps_it_and_is_told_of_the_conflict() -> Test {
    let scratch = Scratch::new("rust-graph-own-workflow")?;
    let dir = demo_at_old(&scratch)?;
    let path = dir.join("codebase.toml");
    let text = fs::read_to_string(&path)?;
    let from = "steps = [\"codebase:check\", \"fmt\", \"clippy\", \"test\"]";
    assert!(text.contains(from), "{text}");
    fs::write(&path, text.replacen(from, "steps = [\"fmt\", \"test\"]", 1))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: our own steps"])?;

    let output = update(&dir)?;
    let listing = out(&output);
    assert!(
        listing
            .contains("conflict  codebase.toml (key workflows.check.steps changed on both sides)"),
        "{listing}\n{}",
        err(&output)
    );
    // The owner's value stays in the file until they decide; `--continue` keeps it.
    let during = contract(&dir)?;
    let list = steps(&during)?;
    assert_eq!(list.len(), 2, "{list:?}");
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    let after = contract(&dir)?;
    let list = steps(&after)?;
    assert_eq!(
        list.iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>(),
        ["fmt", "test"]
    );
    assert!(
        !has_outputs(&after, "clippy"),
        "the layer's tables moved on"
    );
    conform(&dir)?;
    Ok(())
}

#[test]
fn an_owner_who_wrote_outputs_on_clippy_keeps_them() -> Test {
    let scratch = Scratch::new("rust-graph-own-outputs")?;
    let dir = demo_at_old(&scratch)?;
    let path = dir.join("codebase.toml");
    let text = fs::read_to_string(&path)?;
    let at = text.find("[tasks.clippy]").ok_or("clippy")?;
    let from = "outputs = [\"/target/**\"]";
    let offset = text[at..].find(from).ok_or("outputs")? + at;
    let mut edited = text.clone();
    edited.replace_range(
        offset..offset + from.len(),
        "outputs = [\"/target/**\", \"/extra/**\"]",
    );
    fs::write(&path, edited)?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: our own outputs"])?;

    let output = update(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "{listing}\n{}", err(&output));
    assert!(
        listing.contains("kept      tasks.clippy.outputs of codebase.toml: yours"),
        "{listing}"
    );
    let after = contract(&dir)?;
    let outputs: Vec<&str> = after
        .get("tasks")
        .and_then(|t| t.get("clippy"))
        .and_then(|c| c.get("outputs"))
        .and_then(toml::Value::as_array)
        .ok_or("outputs")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(outputs, ["/target/**", "/extra/**"]);
    assert!(
        !has_outputs(&after, "test"),
        "the layer's own table moved on"
    );
    assert_eq!(steps(&after)?.len(), 5);
    conform(&dir)?;
    Ok(())
}
