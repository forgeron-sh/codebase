//! What a git hook needs from the index (MIS-0094, DEC-0067): the staged paths, a snapshot of
//! some staged blobs in a directory, the paths whose working tree differs from the index, and
//! the paths added back to the index. The working tree is never stashed or rewritten here.

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use crate::worktree::{failed, run};
use crate::{GitError, GitErrorKind, git};

/// The paths of NUL-separated `bytes`, lossy, in order.
fn paths(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

/// The files staged for the next commit that exist in it (added, copied, modified, renamed or
/// type-changed; not deleted), relative to `dir`, sorted.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn staged_existing(dir: &Path) -> Result<Vec<String>, GitError> {
    let args = [
        "diff",
        "--cached",
        "--name-only",
        "--relative",
        "--no-renames",
        "--diff-filter=ACMRT",
        "-z",
    ];
    let output = run(dir, &args)?;
    if !output.status.success() {
        return Err(failed("diff --cached", &output));
    }
    let mut files = paths(&output.stdout);
    files.sort();
    files.dedup();
    Ok(files)
}

/// The tracked paths whose working tree differs from the index, relative to `dir`, sorted: the
/// unstaged changes (a deleted file is one).
///
/// # Errors
///
/// `git` is missing or fails.
pub fn unstaged_paths(dir: &Path) -> Result<Vec<String>, GitError> {
    let output = run(dir, &["diff", "--name-only", "--relative", "-z"])?;
    if !output.status.success() {
        return Err(failed("diff", &output));
    }
    let mut files = paths(&output.stdout);
    files.sort();
    files.dedup();
    Ok(files)
}

/// Writes the staged content (the blob of the index, not the working tree) of `files`, paths
/// relative to `dir`, under `into` with their layout (`git checkout-index --prefix`). `into`
/// must exist.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn checkout_index(dir: &Path, files: &[String], into: &Path) -> Result<(), GitError> {
    if files.is_empty() {
        return Ok(());
    }
    let mut prefix = into.as_os_str().to_owned();
    prefix.push("/");
    let mut command = git(dir);
    command
        .arg("checkout-index")
        .arg("-z")
        .arg("--stdin")
        .arg(format!("--prefix={}", prefix.to_string_lossy()))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| GitError {
        kind: if error.kind() == std::io::ErrorKind::NotFound {
            GitErrorKind::NotInstalled
        } else {
            GitErrorKind::Failed
        },
        message: format!("cannot run `git`: {error}"),
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        let mut bytes = Vec::new();
        for file in files {
            bytes.extend_from_slice(file.as_bytes());
            bytes.push(0);
        }
        // A broken pipe means git stopped; its status says why.
        stdin.write_all(&bytes).ok();
    }
    let output = child.wait_with_output().map_err(|error| GitError {
        kind: GitErrorKind::Failed,
        message: format!("cannot run `git`: {error}"),
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("checkout-index", &output))
    }
}

/// Every file of the index under `into` (`git checkout-index -a --prefix`), `strict_index`.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn checkout_all(dir: &Path, into: &Path) -> Result<(), GitError> {
    let mut prefix = into.as_os_str().to_owned();
    prefix.push("/");
    let prefix = format!("--prefix={}", prefix.to_string_lossy());
    let output = run(dir, &["checkout-index", "-a", &prefix])?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("checkout-index -a", &output))
    }
}

/// Adds `files`, paths relative to `dir`, to the index (`git add`), as they are on disk.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn add_paths(dir: &Path, files: &[String]) -> Result<(), GitError> {
    if files.is_empty() {
        return Ok(());
    }
    let mut command = git(dir);
    command
        .args(["add", "--pathspec-from-file=-", "--pathspec-file-nul"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| GitError {
        kind: GitErrorKind::Failed,
        message: format!("cannot run `git`: {error}"),
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        let mut bytes = Vec::new();
        for file in files {
            bytes.extend_from_slice(file.as_bytes());
            bytes.push(0);
        }
        stdin.write_all(&bytes).ok();
    }
    let output = child.wait_with_output().map_err(|error| GitError {
        kind: GitErrorKind::Failed,
        message: format!("cannot run `git`: {error}"),
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("add", &output))
    }
}

/// The path of a file or directory of the git directory of `dir`, as `git rev-parse
/// --git-path` gives it, made absolute.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn git_path(dir: &Path, name: &str) -> Result<std::path::PathBuf, GitError> {
    let output = run(dir, &["rev-parse", "--git-path", name])?;
    if !output.status.success() {
        return Err(failed("rev-parse --git-path", &output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let path = std::path::PathBuf::from(text.trim());
    Ok(if path.is_absolute() {
        path
    } else {
        dir.join(path)
    })
}

/// The unified diff of the file `old` into the file `new`, both named `label` (`a/<label>`,
/// `b/<label>`); empty when they are the same or `git` cannot make it.
#[must_use]
pub fn diff_files(old: &Path, new: &Path, label: &str) -> String {
    let output = std::process::Command::new("git")
        .args(["diff", "--no-index", "--no-color", "--"])
        .arg(old)
        .arg(new)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            out.push_str(&format!("diff --git a/{label} b/{label}\n"));
        } else if line.starts_with("--- ") {
            out.push_str(&format!("--- a/{label}\n"));
        } else if line.starts_with("+++ ") {
            out.push_str(&format!("+++ b/{label}\n"));
        } else if line.starts_with("index ") {
            continue;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
