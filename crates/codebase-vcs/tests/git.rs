//! `GitSource` over real repositories: a plain one, a shallow clone, a sparse checkout and
//! a linked worktree (the shapes TC-05 asks about, DEC-0046). Every repository is built
//! in a temporary directory with a configuration that does not depend on the machine.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_model::FileSource;
use codebase_vcs::{GitErrorKind, GitSource};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-vcs-{name}-{}-{}",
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

fn git(dir: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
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
            "-c",
            "protocol.file.allow=always",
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

fn write(dir: &Path, path: &str, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let target = dir.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, bytes)?;
    Ok(())
}

/// A repository of a few files in two directories, committed.
fn repository(name: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new(name)?;
    let dir = &scratch.0;
    git(dir, &["init", "-q"])?;
    write(dir, "package.json", b"{\"name\":\"root\"}\n")?;
    write(dir, "apps/web/package.json", b"{\"name\":\"web\"}\r\n")?;
    write(dir, "apps/web/src/main.ts", b"export {};\n")?;
    write(dir, "libs/core/package.json", b"{\"name\":\"core\"}\n")?;
    write(dir, "libs/core/empty.txt", b"")?;
    write(
        dir,
        "libs/core/blob.bin",
        &[0, 1, 2, b'\n', 255, 254, b'\r', b'\n', 0],
    )?;
    write(dir, "docs/with space.md", b"# docs\n")?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "init"])?;
    Ok(scratch)
}

const FILES: [&str; 7] = [
    "apps/web/package.json",
    "apps/web/src/main.ts",
    "docs/with space.md",
    "libs/core/blob.bin",
    "libs/core/empty.txt",
    "libs/core/package.json",
    "package.json",
];

fn listed(source: &GitSource) -> Result<Vec<String>, Box<dyn Error>> {
    let mut files = source.files()?;
    files.sort();
    Ok(files)
}

#[test]
fn lists_the_tracked_files_and_reads_their_exact_bytes() -> Test {
    let repo = repository("plain")?;
    let source = GitSource::open(&repo.0)?;
    assert_eq!(listed(&source)?, FILES);
    assert_eq!(source.read("package.json")?, b"{\"name\":\"root\"}\n");
    assert_eq!(
        source.read("apps/web/package.json")?,
        b"{\"name\":\"web\"}\r\n"
    );
    assert_eq!(source.read("libs/core/empty.txt")?, b"");
    assert_eq!(
        source.read("libs/core/blob.bin")?,
        [0, 1, 2, b'\n', 255, 254, b'\r', b'\n', 0]
    );
    let missing = source.read("nope.txt").err().ok_or("expected an error")?;
    assert!(missing.not_found, "{missing}");
    Ok(())
}

#[test]
fn many_reads_through_one_reader_stay_in_step() -> Test {
    let repo = repository("many")?;
    let big: Vec<u8> = (0..2_000_000u32)
        .map(|i| u8::try_from(i % 251).unwrap_or(0))
        .collect();
    write(&repo.0, "big.bin", &big)?;
    git(&repo.0, &["add", "big.bin"])?;
    let source = GitSource::open(&repo.0)?;
    for round in 0..50 {
        assert_eq!(
            source.read("package.json")?,
            b"{\"name\":\"root\"}\n",
            "{round}"
        );
        assert_eq!(source.read("big.bin")?, big, "{round}");
        assert_eq!(source.read("libs/core/empty.txt")?, b"", "{round}");
    }
    Ok(())
}

#[test]
fn untracked_and_ignored_files_are_not_listed_and_unstaged_edits_are_not_seen() -> Test {
    let repo = repository("untracked")?;
    write(&repo.0, "untracked/package.json", b"{}")?;
    write(&repo.0, ".gitignore", b"ignored/\n")?;
    write(&repo.0, "ignored/package.json", b"{}")?;
    write(&repo.0, "package.json", b"{\"name\":\"edited\"}\n")?;
    let source = GitSource::open(&repo.0)?;
    let files = listed(&source)?;
    assert!(
        !files.iter().any(|f| f.starts_with("untracked")),
        "{files:?}"
    );
    assert!(!files.iter().any(|f| f.starts_with("ignored")), "{files:?}");
    assert!(!files.contains(&".gitignore".to_owned()), "{files:?}");
    assert_eq!(source.read("package.json")?, b"{\"name\":\"root\"}\n");
    // Staging is what makes a change part of the repository.
    git(&repo.0, &["add", "package.json", "untracked"])?;
    let source = GitSource::open(&repo.0)?;
    assert_eq!(source.read("package.json")?, b"{\"name\":\"edited\"}\n");
    assert!(listed(&source)?.contains(&"untracked/package.json".to_owned()));
    Ok(())
}

#[test]
fn a_subdirectory_is_a_root_of_its_own() -> Test {
    let repo = repository("subdir")?;
    let source = GitSource::open(&repo.0.join("apps"))?;
    assert_eq!(listed(&source)?, ["web/package.json", "web/src/main.ts"]);
    assert_eq!(source.read("web/src/main.ts")?, b"export {};\n");
    Ok(())
}

#[test]
fn a_shallow_clone_is_listed_and_read() -> Test {
    let origin = repository("shallow-origin")?;
    write(&origin.0, "second.txt", b"two\n")?;
    git(&origin.0, &["add", "-A"])?;
    git(&origin.0, &["commit", "-q", "-m", "second"])?;
    let clone = Scratch::new("shallow-clone")?;
    let target = clone.0.join("clone");
    let origin_path = origin.0.to_str().ok_or("non-UTF-8 path")?;
    let target_path = target.to_str().ok_or("non-UTF-8 path")?;
    // `--no-local` makes `--depth` count for a clone from a path.
    git(
        &clone.0,
        &[
            "clone",
            "-q",
            "--no-local",
            "--depth",
            "1",
            origin_path,
            target_path,
        ],
    )?;
    let source = GitSource::open(&target)?;
    let mut expected: Vec<String> = FILES.iter().map(|f| (*f).to_owned()).collect();
    expected.push("second.txt".to_owned());
    expected.sort();
    assert_eq!(listed(&source)?, expected);
    assert_eq!(source.read("second.txt")?, b"two\n");
    Ok(())
}

#[test]
fn a_sparse_checkout_lists_and_reads_the_files_it_left_out() -> Test {
    let origin = repository("sparse-origin")?;
    let clone = Scratch::new("sparse-clone")?;
    let target = clone.0.join("clone");
    let origin_path = origin.0.to_str().ok_or("non-UTF-8 path")?;
    let target_path = target.to_str().ok_or("non-UTF-8 path")?;
    git(
        &clone.0,
        &["clone", "-q", "--no-checkout", origin_path, target_path],
    )?;
    git(&target, &["sparse-checkout", "init", "--cone"])?;
    git(&target, &["sparse-checkout", "set", "libs/core"])?;
    git(&target, &["checkout", "-q", "main"])?;
    assert!(
        !target.join("apps/web/package.json").exists(),
        "the premise: the file is not on disk"
    );
    let source = GitSource::open(&target)?;
    assert_eq!(listed(&source)?, FILES);
    assert_eq!(
        source.read("apps/web/package.json")?,
        b"{\"name\":\"web\"}\r\n"
    );
    assert_eq!(
        source.read("libs/core/package.json")?,
        b"{\"name\":\"core\"}\n"
    );
    Ok(())
}

#[test]
fn a_linked_worktree_is_listed_and_read() -> Test {
    let repo = repository("worktree")?;
    let other = Scratch::new("worktree-linked")?;
    let target = other.0.join("linked");
    let target_path = target.to_str().ok_or("non-UTF-8 path")?;
    git(
        &repo.0,
        &["worktree", "add", "-q", "-b", "other", target_path],
    )?;
    write(&target, "only-in-linked.txt", b"x\n")?;
    git(&target, &["add", "only-in-linked.txt"])?;
    let source = GitSource::open(&target)?;
    let files = listed(&source)?;
    assert!(
        files.contains(&"only-in-linked.txt".to_owned()),
        "{files:?}"
    );
    assert_eq!(files.len(), FILES.len() + 1);
    assert_eq!(source.read("only-in-linked.txt")?, b"x\n");
    assert_eq!(source.read("package.json")?, b"{\"name\":\"root\"}\n");
    // The main worktree does not see the file the other one staged.
    let main = GitSource::open(&repo.0)?;
    assert_eq!(listed(&main)?, FILES);
    Ok(())
}

#[test]
fn a_directory_outside_any_repository_is_an_error_of_its_own() -> Test {
    let scratch = Scratch::new("not-a-repository")?;
    let error = GitSource::open(&scratch.0)
        .err()
        .ok_or("expected an error")?;
    assert_eq!(error.kind, GitErrorKind::NotARepository, "{error}");
    Ok(())
}

#[test]
fn an_empty_repository_has_no_files() -> Test {
    let scratch = Scratch::new("empty")?;
    git(&scratch.0, &["init", "-q"])?;
    let source = GitSource::open(&scratch.0)?;
    assert!(source.files()?.is_empty());
    Ok(())
}
