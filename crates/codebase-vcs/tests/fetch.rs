//! Fetching a directory of a git repository at a tag or branch (DEC-0015, DEC-0046): the
//! files, the commit and the tree hash of the directory, through the `git` command line,
//! against a repository the test creates. No network.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_vcs::Fetcher;

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-fetch-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn write(dir: &Path, path: &str, bytes: &[u8]) -> Test {
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(full, bytes)?;
    Ok(())
}

fn commit_all(dir: &Path, message: &str) -> Test {
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", message])?;
    Ok(())
}

fn url(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

fn policy() -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("policy")?;
    git(&scratch.0, &["init", "-q"])?;
    write(&scratch.0, "layers/base/layer.toml", b"name = \"base\"\r\n")?;
    write(&scratch.0, "layers/base/files/a.txt", b"a\n")?;
    let all_bytes: Vec<u8> = (0..=255).collect();
    write(&scratch.0, "layers/base/files/bytes.bin", &all_bytes)?;
    write(&scratch.0, "layers/ts/layer.toml", b"name = \"ts\"\n")?;
    write(&scratch.0, "README.md", b"policy\n")?;
    commit_all(&scratch.0, "v1")?;
    git(&scratch.0, &["tag", "v1"])?;
    Ok(scratch)
}

#[test]
fn a_subdirectory_is_fetched_at_a_tag_with_its_commit_and_tree() -> Test {
    let repo = policy()?;
    let mut fetcher = Fetcher::new();
    let fetched = fetcher.fetch(&url(&repo.0), Some("v1"), Some("layers/base"))?;
    assert_eq!(fetched.commit, git(&repo.0, &["rev-parse", "v1^{commit}"])?);
    assert_eq!(
        fetched.tree,
        git(&repo.0, &["rev-parse", "v1:layers/base"])?
    );
    let paths: Vec<&str> = fetched.files.keys().map(String::as_str).collect();
    assert_eq!(paths, ["files/a.txt", "files/bytes.bin", "layer.toml"]);
    // Bytes are exact: no line-ending conversion, no truncation of binary data.
    assert_eq!(
        fetched.files.get("layer.toml").map(Vec::as_slice),
        Some(&b"name = \"base\"\r\n"[..])
    );
    let all_bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(fetched.files.get("files/bytes.bin"), Some(&all_bytes));
    Ok(())
}

#[test]
fn the_whole_repository_and_the_default_branch_can_be_fetched() -> Test {
    let repo = policy()?;
    let mut fetcher = Fetcher::new();
    let fetched = fetcher.fetch(&url(&repo.0), None, None)?;
    assert!(fetched.files.contains_key("README.md"));
    assert!(fetched.files.contains_key("layers/ts/layer.toml"));
    assert_eq!(fetched.tree, git(&repo.0, &["rev-parse", "HEAD^{tree}"])?);
    Ok(())
}

#[test]
fn two_directories_of_one_repository_are_fetched_from_one_clone() -> Test {
    let repo = policy()?;
    let mut fetcher = Fetcher::new();
    let base = fetcher.fetch(&url(&repo.0), Some("v1"), Some("layers/base"))?;
    // The repository is removed: the second directory can only come from what was fetched.
    let ts = {
        let moved = repo.0.with_extension("gone");
        fs::rename(&repo.0, &moved)?;
        let result = fetcher.fetch(&url(&repo.0), Some("v1"), Some("layers/ts"));
        fs::rename(&moved, &repo.0)?;
        result?
    };
    assert_eq!(base.commit, ts.commit);
    assert_eq!(
        ts.files.keys().map(String::as_str).collect::<Vec<_>>(),
        ["layer.toml"]
    );
    Ok(())
}

#[test]
fn a_moved_tag_gives_another_commit_and_a_change_elsewhere_keeps_the_subtree() -> Test {
    let repo = policy()?;
    let mut fetcher = Fetcher::new();
    let before_base = fetcher.fetch(&url(&repo.0), Some("v1"), Some("layers/base"))?;
    let before_ts = fetcher.fetch(&url(&repo.0), Some("v1"), Some("layers/ts"))?;
    write(
        &repo.0,
        "layers/ts/layer.toml",
        b"name = \"ts\"\nversion = \"2\"\n",
    )?;
    commit_all(&repo.0, "change ts")?;
    git(&repo.0, &["tag", "-f", "v1"])?;
    let mut again = Fetcher::new();
    let after_base = again.fetch(&url(&repo.0), Some("v1"), Some("layers/base"))?;
    let after_ts = again.fetch(&url(&repo.0), Some("v1"), Some("layers/ts"))?;
    assert_ne!(before_base.commit, after_base.commit);
    assert_eq!(before_base.tree, after_base.tree, "base did not change");
    assert_ne!(before_ts.tree, after_ts.tree, "ts did");
    Ok(())
}

#[test]
fn a_missing_reference_or_directory_is_an_error_that_names_it() -> Test {
    let repo = policy()?;
    let mut fetcher = Fetcher::new();
    let no_ref = fetcher
        .fetch(&url(&repo.0), Some("v9"), None)
        .err()
        .ok_or("no such tag")?;
    assert!(no_ref.message.contains("v9"), "{}", no_ref.message);
    let no_dir = fetcher
        .fetch(&url(&repo.0), Some("v1"), Some("layers/nope"))
        .err()
        .ok_or("no such directory")?;
    assert!(no_dir.message.contains("layers/nope"), "{}", no_dir.message);
    let no_repo = fetcher
        .fetch(&url(&repo.0.join("missing")), Some("v1"), None)
        .err()
        .ok_or("no such repository")?;
    assert!(!no_repo.message.is_empty());
    Ok(())
}
