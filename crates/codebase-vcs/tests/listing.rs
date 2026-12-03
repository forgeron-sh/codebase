//! Milestone J2 of MIS-0042, the listing of observe: `list_paths` gives the tracked files and the
//! untracked files that are not ignored, NUL-separated, relative to the directory; an ignored
//! directory and `.git/` are never listed; a tracked file absent from the disk is still listed;
//! reading stops past the bytes asked for; a directory outside any repository is
//! `NotARepository`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_vcs::{GitErrorKind, list_paths};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbv-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn write(&self, path: &str, text: &str) -> Test {
        let path = self.0.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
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
            "-c",
            "core.autocrlf=false",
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

fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn sorted(bytes: &[u8]) -> Vec<String> {
    let mut paths: Vec<String> = bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    paths.sort();
    paths
}

#[test]
fn tracked_and_untracked_not_ignored_files_are_listed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("list")?;
    repo.write(".gitignore", "target/\n*.log\n")?;
    repo.write("src/lib.rs", "lib\n")?;
    repo.write("gone.txt", "gone\n")?;
    git(&repo.0, &["init", "-q"])?;
    git(&repo.0, &["add", "-A"])?;
    git(&repo.0, &["commit", "-q", "-m", "fixture"])?;
    repo.write("src/new.rs", "new\n")?;
    repo.write("target/debug/out", "ignored\n")?;
    repo.write("run.log", "ignored\n")?;
    fs::remove_file(repo.0.join("gone.txt"))?;
    let listed = list_paths(&repo.0, 1 << 20)?;
    assert!(listed.complete);
    assert_eq!(
        sorted(&listed.bytes),
        [".gitignore", "gone.txt", "src/lib.rs", "src/new.rs"]
    );
    assert!(listed.bytes.ends_with(&[0]));
    // From a subdirectory, the paths are relative to it.
    let below = list_paths(&repo.0.join("src"), 1 << 20)?;
    assert_eq!(sorted(&below.bytes), ["lib.rs", "new.rs"]);
    Ok(())
}

#[test]
fn reading_stops_past_the_bytes_asked_for() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("limit")?;
    for n in 0..200 {
        repo.write(&format!("file-{n:03}.txt"), "x\n")?;
    }
    git(&repo.0, &["init", "-q"])?;
    let all = list_paths(&repo.0, 1 << 20)?;
    assert!(all.complete);
    assert_eq!(all.bytes.len(), 200 * "file-000.txt\0".len());
    let cut = list_paths(&repo.0, 100)?;
    assert!(!cut.complete);
    assert_eq!(cut.bytes.len(), 100);
    Ok(())
}

#[test]
fn outside_a_repository_is_not_a_repository() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // The temporary directory is outside any repository on the machines that run the tests.
    let dir = Scratch::new("none")?;
    let error = list_paths(&dir.0, 1 << 20)
        .err()
        .ok_or("listed outside a repository")?;
    assert_eq!(
        error.kind,
        GitErrorKind::NotARepository,
        "{}",
        error.message
    );
    Ok(())
}
