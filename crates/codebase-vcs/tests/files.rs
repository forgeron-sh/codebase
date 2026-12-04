//! MIS-0054 K2: `list_files` gives the files of the working tree as git lists them (tracked, or
//! untracked and not ignored, `git ls-files -z --cached --others --exclude-standard`) with the
//! mode of the index for a tracked file: the executable bit of Windows, where the disk has none.
//! Sorted by bytes, each path once, ignored files and `.git/` never listed.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_vcs::{GitErrorKind, ListedFile, list_files};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbv-files-{name}-{}-{}",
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

fn listed(path: &str, mode: Option<u32>) -> ListedFile {
    ListedFile {
        path: path.to_owned(),
        mode,
        non_utf8: false,
    }
}

#[test]
fn the_files_come_with_the_mode_of_the_index() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("modes")?;
    repo.write(".gitignore", "target/\n*.log\n")?;
    repo.write("src/lib.rs", "lib\n")?;
    repo.write("run.sh", "#!/bin/sh\n")?;
    repo.write("gone.txt", "gone\n")?;
    git(&repo.0, &["init", "-q"])?;
    git(&repo.0, &["add", "-A"])?;
    // The mode of the index, on every system: on Windows the disk has no executable bit.
    git(&repo.0, &["update-index", "--chmod=+x", "run.sh"])?;
    git(&repo.0, &["commit", "-q", "-m", "fixture"])?;
    repo.write("src/new.rs", "new\n")?;
    repo.write("target/debug/out", "ignored\n")?;
    repo.write("run.log", "ignored\n")?;
    fs::remove_file(repo.0.join("gone.txt"))?;
    let files = list_files(&repo.0)?;
    assert_eq!(
        files,
        [
            listed(".gitignore", Some(0o100_644)),
            listed("gone.txt", Some(0o100_644)),
            listed("run.sh", Some(0o100_755)),
            listed("src/lib.rs", Some(0o100_644)),
            listed("src/new.rs", None),
        ]
    );
    Ok(())
}

#[test]
fn paths_are_sorted_by_bytes() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("sorted")?;
    for path in ["b", "B", "a/b", "a.b", "中"] {
        repo.write(path, "x\n")?;
    }
    git(&repo.0, &["init", "-q"])?;
    git(&repo.0, &["add", "-A"])?;
    let paths: Vec<String> = list_files(&repo.0)?.into_iter().map(|f| f.path).collect();
    // `-z` paths are raw: the bytes of `中` are above those of ASCII.
    assert_eq!(paths, ["B", "a.b", "a/b", "b", "中"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_has_the_mode_of_a_link() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("links")?;
    repo.write("target.txt", "t\n")?;
    std::os::unix::fs::symlink("target.txt", repo.0.join("link"))?;
    git(&repo.0, &["init", "-q"])?;
    git(&repo.0, &["add", "-A"])?;
    let files = list_files(&repo.0)?;
    assert_eq!(
        files,
        [
            listed("link", Some(0o120_000)),
            listed("target.txt", Some(0o100_644)),
        ]
    );
    Ok(())
}

#[test]
fn a_directory_outside_a_repository_is_not_a_repository() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let dir = Scratch::new("none")?;
    // A fresh temporary directory may sit inside a repository on a developer machine: only
    // assert when it does not.
    if let Err(error) = list_files(&dir.0) {
        assert_eq!(error.kind, GitErrorKind::NotARepository);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf_8_is_listed_and_marked() -> Test {
    use std::os::unix::ffi::OsStrExt;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("bytes")?;
    repo.write("ok.txt", "x\n")?;
    fs::write(
        repo.0.join(std::ffi::OsStr::from_bytes(b"bad\xff.txt")),
        "y\n",
    )?;
    git(&repo.0, &["init", "-q"])?;
    git(&repo.0, &["add", "ok.txt"])?;
    // One tracked name (`ok.txt`) and one untracked (`bad\xff.txt`), then the other way round.
    let files = list_files(&repo.0)?;
    let bad: Vec<&ListedFile> = files.iter().filter(|f| f.non_utf8).collect();
    assert_eq!(bad.len(), 1, "{files:?}");
    assert_eq!(bad.first().map(|f| f.mode), Some(None));
    git(&repo.0, &["add", "-A"])?;
    let files = list_files(&repo.0)?;
    let bad: Vec<&ListedFile> = files.iter().filter(|f| f.non_utf8).collect();
    assert_eq!(bad.len(), 1, "{files:?}");
    assert_eq!(bad.first().map(|f| f.mode), Some(Some(0o100_644)));
    assert!(files.iter().any(|f| f.path == "ok.txt" && !f.non_utf8));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_valid_name_before_one_that_is_not_utf_8_is_not_marked() -> Test {
    use std::os::unix::ffi::OsStrExt;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = Scratch::new("neighbour")?;
    repo.write("a/package.json", "{}\n")?;
    repo.write("a/z.txt", "z\n")?;
    fs::write(
        repo.0
            .join(std::ffi::OsStr::from_bytes(b"a/package.json\xff")),
        "y\n",
    )?;
    git(&repo.0, &["init", "-q"])?;
    for add in [false, true] {
        if add {
            git(&repo.0, &["add", "-A"])?;
        }
        let files = list_files(&repo.0)?;
        let flagged: Vec<&str> = files
            .iter()
            .filter(|f| f.non_utf8)
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(flagged.len(), 1, "{files:?}");
        assert!(
            flagged.iter().all(|p| p.starts_with("a/package.json")),
            "{files:?}"
        );
        assert!(
            files
                .iter()
                .any(|f| f.path == "a/package.json" && !f.non_utf8),
            "{files:?}"
        );
        assert!(files.iter().any(|f| f.path == "a/z.txt" && !f.non_utf8));
    }
    Ok(())
}
