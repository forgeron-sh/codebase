//! Layers fetched from git (`git:` and `gh:` sources go through the `git` subprocess,
//! DEC-0046), pinned by commit and tree hash, and the refusal of a moved tag (DEC-0015).
//!
//! The "remote" is a repository the test creates in a temporary directory: no network. The
//! `gh:` form only differs by the URL it expands to, which `codebase-template` tests.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{
    Scratch, Test, assert_same_files, code, codebase, err, generated, git, golden, init_repository,
    out, parse_toml,
};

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

/// A git repository holding the fixture policy, tagged `v1`.
fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let repo = scratch.0.join("policy-repo");
    copy_dir(&support::repo_root().join("tests/fixtures/layers"), &repo)?;
    git(&repo, &["init", "-q"])?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "policy"])?;
    git(&repo, &["tag", "v1"])?;
    Ok(repo)
}

fn new_from(scratch: &Scratch, policy: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            policy,
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    Ok(scratch.0.join("demo"))
}

#[test]
fn new_from_a_git_policy_pins_commit_and_tree_and_matches_the_path_render() -> Test {
    let scratch = Scratch::new("git-new")?;
    let repo = policy_repository(&scratch)?;
    let policy = format!("git:{}@v1", repo.to_string_lossy());
    let target = new_from(&scratch, &policy)?;
    assert_same_files(
        &generated(&target)?,
        &golden("simple")?,
        "a render from git",
    );

    let lock = parse_toml(&fs::read_to_string(target.join("codebase.lock"))?)?;
    let layers = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("[[layer]]")?;
    assert_eq!(layers.len(), 2);
    let commit = git(&repo, &["rev-parse", "v1^{commit}"])?;
    for layer in layers {
        let name = layer
            .get("name")
            .and_then(toml::Value::as_str)
            .ok_or("name")?;
        let source = layer
            .get("source")
            .and_then(toml::Value::as_str)
            .ok_or("source")?;
        assert_eq!(
            source,
            format!("git:{}//layers/{name}@v1", repo.to_string_lossy())
        );
        assert_eq!(layer.get("tag").and_then(toml::Value::as_str), Some("v1"));
        assert_eq!(
            layer.get("commit").and_then(toml::Value::as_str),
            Some(commit.as_str())
        );
        assert_eq!(
            layer.get("tree").and_then(toml::Value::as_str),
            Some(git(&repo, &["rev-parse", &format!("v1:layers/{name}")])?.as_str())
        );
    }
    Ok(())
}

#[test]
fn add_from_a_git_layer_works_and_a_moved_tag_is_refused() -> Test {
    let scratch = Scratch::new("git-add")?;
    let repo = policy_repository(&scratch)?;
    let policy = format!("git:{}@v1", repo.to_string_lossy());
    let target = new_from(&scratch, &policy)?;
    init_repository(&target)?;

    let first = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&first), 0, "stderr: {}", err(&first));
    assert!(target.join("packages/core/package.json").exists());

    // Someone moves the tag to a commit that changes the `ts` layer.
    fs::write(
        repo.join("layers/ts/kinds/package/files/README.md.j2"),
        "# {{ name }} (moved)\n",
    )?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "change ts"])?;
    git(&repo, &["tag", "-f", "v1"])?;

    let refused = codebase(&target, &["add", "package", "second", "--lang", "ts"])?;
    assert_eq!(code(&refused), 1);
    assert!(err(&refused).contains("CBK-0406"), "{}", err(&refused));
    assert!(
        err(&refused).contains("v1") && err(&refused).contains("--accept-moved-tag"),
        "{}",
        err(&refused)
    );
    assert!(!target.join("packages/second").exists());

    let accepted = codebase(
        &target,
        &[
            "add",
            "package",
            "second",
            "--lang",
            "ts",
            "--accept-moved-tag",
        ],
    )?;
    assert_eq!(code(&accepted), 0, "stderr: {}", err(&accepted));
    assert!(fs::read_to_string(target.join("packages/second/README.md"))?.contains("(moved)"));
    let lock = parse_toml(&fs::read_to_string(target.join("codebase.lock"))?)?;
    let new_commit = git(&repo, &["rev-parse", "v1^{commit}"])?;
    let ts = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .and_then(|layers| {
            layers
                .iter()
                .find(|l| l.get("name").and_then(toml::Value::as_str) == Some("ts"))
        })
        .ok_or("ts")?;
    assert_eq!(
        ts.get("commit").and_then(toml::Value::as_str),
        Some(new_commit.as_str())
    );
    Ok(())
}

#[test]
fn a_tag_moved_to_a_commit_that_leaves_the_layer_alone_is_not_a_problem() -> Test {
    let scratch = Scratch::new("git-add-same-tree")?;
    let repo = policy_repository(&scratch)?;
    let policy = format!("git:{}@v1", repo.to_string_lossy());
    let target = new_from(&scratch, &policy)?;
    fs::write(repo.join("NOTES.md"), "unrelated\n")?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "docs"])?;
    git(&repo, &["tag", "-f", "v1"])?;
    let output = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    Ok(())
}

#[test]
fn a_git_source_that_cannot_be_fetched_is_an_environment_error_that_names_it() -> Test {
    let scratch = Scratch::new("git-missing")?;
    let missing = scratch.0.join("nowhere");
    let policy = format!("git:{}@v1", missing.to_string_lossy());
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--defaults",
        ],
    )?;
    assert_eq!(code(&output), 4, "{}", out(&output));
    assert!(err(&output).contains("nowhere"), "{}", err(&output));
    assert!(!scratch.0.join("demo").exists());
    Ok(())
}
