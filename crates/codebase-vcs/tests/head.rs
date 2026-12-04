//! The branch and the commit `HEAD` points to (MIS-0051, the `git` value of a `when`): on a
//! branch, on a branch named with a `/`, detached and in a repository with no commit.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_vcs::{head_branch, head_commit, head_sha};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-vcs-head-{}-{}",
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

fn git(dir: &Path, args: &[&str]) -> Test {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn committed() -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new()?;
    git(&scratch.0, &["init", "-q"])?;
    fs::write(scratch.0.join("a.txt"), b"a\n")?;
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "init"])?;
    Ok(scratch)
}

#[test]
fn a_branch_gives_its_name_and_the_commit() -> Test {
    let repo = committed()?;
    assert_eq!(head_branch(&repo.0)?, "main");
    let sha = head_sha(&repo.0)?;
    assert_eq!(sha.len(), 40);
    assert_eq!(sha, head_commit(&repo.0)?);
    Ok(())
}

#[test]
fn a_branch_with_a_slash_keeps_it() -> Test {
    let repo = committed()?;
    git(&repo.0, &["checkout", "-q", "-b", "feature/a/b"])?;
    assert_eq!(head_branch(&repo.0)?, "feature/a/b");
    Ok(())
}

#[test]
fn a_detached_head_has_no_branch_but_a_commit() -> Test {
    let repo = committed()?;
    git(&repo.0, &["checkout", "-q", "--detach"])?;
    assert_eq!(head_branch(&repo.0)?, "");
    assert_eq!(head_sha(&repo.0)?.len(), 40);
    Ok(())
}

#[test]
fn a_tag_named_like_the_branch_does_not_change_the_name() -> Test {
    let repo = committed()?;
    git(&repo.0, &["tag", "main"])?;
    assert_eq!(head_branch(&repo.0)?, "main");
    Ok(())
}

#[test]
fn a_repository_with_no_commit_has_a_branch_and_no_sha() -> Test {
    let scratch = Scratch::new()?;
    git(&scratch.0, &["init", "-q"])?;
    assert_eq!(head_branch(&scratch.0)?, "main");
    assert_eq!(head_sha(&scratch.0)?, "");
    Ok(())
}
