//! Milestone J4 acceptance check: unified diffs are right. For every case that has a `diff`
//! file, the diff of `base` against `upstream` equals the file (written by hand), and its
//! hunks equal those of `git diff --no-index -U3` run with the same algorithm.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use codebase_update::unified_diff;

type Test = Result<(), Box<dyn Error>>;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/merge")
}

/// The cases that have a `diff`, `base` and `upstream`.
fn cases() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(fixtures())? {
        let path = entry?.path();
        if path.join("diff").exists()
            && path.join("base").exists()
            && path.join("upstream").exists()
        {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn text(dir: &Path, name: &str) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(fs::read(dir.join(name))?)?)
}

fn ours(dir: &Path) -> Result<String, Box<dyn Error>> {
    Ok(unified_diff(
        "a/dir/file.txt",
        "b/dir/file.txt",
        &text(dir, "base")?,
        &text(dir, "upstream")?,
    ))
}

/// From the first hunk header on: the file headers differ by the names of the files.
fn hunks(diff: &str) -> String {
    diff.lines()
        .skip_while(|line| !line.starts_with("@@"))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn the_cases_are_all_there() -> Result<(), Box<dyn Error>> {
    let names: Vec<String> = cases()?
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    for required in [
        "far-apart",
        "adjacent",
        "overlapping",
        "conflicts-separate",
        "conflicts-joined",
        "final-newline-added-upstream",
        "empty-base",
        "file-unchanged-upstream",
        "diff-two-hunks",
        "diff-joined-hunks",
        "diff-seven-lines-apart",
        "diff-delete-all",
        "diff-insert-only",
    ] {
        assert!(names.iter().any(|name| name == required), "{required}");
    }
    Ok(())
}

#[test]
fn the_diff_equals_the_stored_file() -> Test {
    for dir in cases()? {
        assert_eq!(ours(&dir)?, text(&dir, "diff")?, "{}", dir.display());
    }
    Ok(())
}

#[test]
fn the_hunks_equal_those_of_git() -> Test {
    for dir in cases()? {
        let empty = tempfile_config(&dir)?;
        let output = Command::new("git")
            .args([
                "-c",
                "core.autocrlf=false",
                "diff",
                "--no-index",
                "--no-indent-heuristic",
                "--diff-algorithm=myers",
                "-U3",
                "--",
                "base",
                "upstream",
            ])
            .current_dir(&dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &empty)
            .stdin(Stdio::null())
            .output()?;
        fs::remove_file(&empty).ok();
        // Exit status 1 means "the files differ".
        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "git failed in {}",
            dir.display()
        );
        let git = String::from_utf8(output.stdout)?;
        assert_eq!(hunks(&ours(&dir)?), hunks(&git), "{}", dir.display());
    }
    Ok(())
}

/// An empty file to stand for the user's git configuration, so that nothing of the machine
/// changes the output.
fn tempfile_config(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let path = std::env::temp_dir().join(format!(
        "codebase-diff-config-{}-{name}",
        std::process::id()
    ));
    fs::write(&path, b"")?;
    Ok(path)
}

#[test]
fn identical_texts_have_no_diff() {
    assert_eq!(unified_diff("a/x", "b/x", "same\n", "same\n"), "");
}

#[test]
fn a_diff_is_deterministic() {
    let old = "a\nb\nc\n";
    let new = "a\nB\nc\n";
    assert_eq!(
        unified_diff("a/x", "b/x", old, new),
        unified_diff("a/x", "b/x", old, new)
    );
}
