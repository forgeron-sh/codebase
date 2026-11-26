//! Shared by the checks of `codebase update` (MIS-0012): the git policy of the three versions
//! under `tests/fixtures/update/cli/`, a repository made from it at v1.0.0, and the files a
//! test compares before and after a command.
//!
//! The policy is a git repository the test creates (no network): one commit and one tag per
//! version, `layers/base` and `layers/kit` at each. The repository of the developer is made
//! with `codebase new --policy git:<path>@v1.0.0 --layer base --layer kit --defaults` and
//! `codebase add tool lint`, then committed with a `git` that reads no machine configuration.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Scratch, Test, code, codebase, err, git, init_repository, repo_root, tree};

pub const TODAY: &str = "2026-11-23";

/// Stages every file, hashing each one again. Two versions of a fixture that have the same size
/// and are written within one tick of a coarse file clock (Windows) look unchanged to git's
/// racy-timestamp check, and would be committed with the old content.
pub fn stage_all(dir: &Path) -> Test {
    git(dir, &["read-tree", "--empty"])?;
    git(dir, &["add", "-A"])?;
    Ok(())
}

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

/// The policy repository, tagged `v1.0.0`, `v1.1.0` and `v2.0.0`.
pub fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn std::error::Error>> {
    policy_repository_with(scratch, None)
}

/// The policy repository, with the files of `tests/fixtures/update/<overlay>/<version>/` copied
/// over each version that has such a directory: MIS-0013 adds migrations and what they need to
/// move (`migrations/<name>`, which has a `v2.0.0` only), MIS-0015 adds a rule of the layer
/// `base` (`pending`).
pub fn policy_repository_with(
    scratch: &Scratch,
    overlay: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for version in ["v1.0.0", "v1.1.0", "v2.0.0"] {
        let layers = repo.join("layers");
        if layers.exists() {
            fs::remove_dir_all(&layers)?;
        }
        copy_dir(
            &repo_root().join("tests/fixtures/update/cli").join(version),
            &repo,
        )?;
        if let Some(overlay) = overlay {
            let extra = repo_root()
                .join("tests/fixtures/update")
                .join(overlay)
                .join(version);
            if extra.exists() {
                copy_dir(&extra, &repo)?;
            }
        }
        stage_all(&repo)?;
        git(
            &repo,
            &["commit", "-q", "-m", &format!("release {version}")],
        )?;
        git(&repo, &["tag", version])?;
    }
    Ok(repo)
}

/// The policy as a `--policy` source at a tag.
pub fn policy_at(repo: &Path, tag: &str) -> String {
    format!("git:{}@{tag}", repo.to_string_lossy())
}

/// `codebase new <name>` and `codebase add tool lint` at `tag`, in `parent`; not committed.
pub fn new_at(
    parent: &Path,
    name: &str,
    repo: &Path,
    tag: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let policy = policy_at(repo, tag);
    let output = codebase(
        parent,
        &[
            "new",
            name,
            "--policy",
            &policy,
            "--layer",
            "base",
            "--layer",
            "kit",
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = parent.join(name);
    let output = codebase(&dir, &["add", "tool", "lint"])?;
    assert_eq!(code(&output), 0, "add: {}", err(&output));
    Ok(dir)
}

/// A repository at v1.0.0 (`<scratch>/work/demo`), committed, and the policy repository.
pub fn repository_at_v1(
    scratch: &Scratch,
) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    repository_at_v1_with(scratch, None)
}

/// [`repository_at_v1`] for a policy whose v2.0.0 has the files of an overlay.
pub fn repository_at_v1_with(
    scratch: &Scratch,
    overlay: Option<&str>,
) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let repo = policy_repository_with(scratch, overlay)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let dir = new_at(&work, "demo", &repo, "v1.0.0")?;
    init_repository(&dir)?;
    Ok((dir, repo))
}

/// What a fresh `codebase new` and `add` give at `tag`, in another directory named `demo`.
pub fn fresh_at(
    scratch: &Scratch,
    repo: &Path,
    tag: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let parent = scratch.0.join(format!("fresh-{tag}"));
    fs::create_dir_all(&parent)?;
    new_at(&parent, "demo", repo, tag)
}

/// The files of a working tree by `/` path, and what `git status --porcelain` says.
pub type Snapshot = (BTreeMap<String, Vec<u8>>, String);

/// Every file of the working tree, and `git status --porcelain`.
pub fn snapshot(dir: &Path) -> Result<Snapshot, Box<dyn std::error::Error>> {
    Ok((
        tree(dir)?,
        git(dir, &["status", "--porcelain", "--untracked-files=all"])?,
    ))
}

/// A committed local edit of `path`: `from` becomes `to`.
pub fn edit_and_commit(dir: &Path, path: &str, from: &str, to: &str) -> Test {
    let text = fs::read_to_string(dir.join(path))?;
    assert!(text.contains(from), "{path} has no `{from}`");
    fs::write(dir.join(path), text.replacen(from, to, 1))?;
    stage_all(dir)?;
    git(dir, &["commit", "-q", "-m", "chore: a local edit"])?;
    Ok(())
}

pub fn expect(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(
        repo_root().join("tests/expect/update").join(name),
    )?)
}
