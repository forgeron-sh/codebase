//! What a pending update needs from `git` (design/04 section 5.6, DEC-0046): the commit `HEAD`
//! points to, the content of a file at a commit, and the index put back in step with it.

use std::path::Path;
use std::process::{Output, Stdio};

use crate::{GitError, GitErrorKind, git};

/// A file as a commit holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommittedFile {
    pub bytes: Vec<u8>,
    /// The mode is `100755`.
    pub executable: bool,
}

fn run(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    git(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                GitError {
                    kind: GitErrorKind::NotInstalled,
                    message: "`git` is not installed or not on the PATH".to_owned(),
                }
            } else {
                GitError {
                    kind: GitErrorKind::Failed,
                    message: format!("cannot run `git`: {error}"),
                }
            }
        })
}

fn failed(what: &str, output: &Output) -> GitError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first = stderr.lines().next().unwrap_or("git failed").trim();
    GitError {
        kind: GitErrorKind::Failed,
        message: format!("`git {what}` failed: {first}"),
    }
}

fn checked(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    let output = run(dir, args)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed(&args.join(" "), &output))
    }
}

/// The commit `HEAD` points to, as a full hexadecimal id.
///
/// # Errors
///
/// `git` is missing, `dir` is not in a repository, or `HEAD` points to no commit.
pub fn head_commit(dir: &Path) -> Result<String, GitError> {
    let output = checked(dir, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The content of `path` (relative to `dir`, `/` separators) in `commit`: `Ok(None)` when the
/// commit does not hold the file. Bytes are the blob's, with no conversion of line endings.
///
/// # Errors
///
/// `git` is missing or fails, or the commit is not known.
pub fn file_at(dir: &Path, commit: &str, path: &str) -> Result<Option<CommittedFile>, GitError> {
    let listing = checked(dir, &["ls-tree", "-z", commit, "--", path])?;
    let text = String::from_utf8_lossy(&listing.stdout).into_owned();
    // `<mode> blob <oid>\t<path>`, one record, ended by NUL.
    let Some(record) = text.split('\0').find(|record| !record.is_empty()) else {
        return Ok(None);
    };
    let Some((meta, _)) = record.split_once('\t') else {
        return Ok(None);
    };
    let mut fields = meta.split(' ');
    let (Some(mode), Some(kind), Some(oid)) = (fields.next(), fields.next(), fields.next()) else {
        return Ok(None);
    };
    if kind != "blob" {
        return Ok(None);
    }
    let blob = checked(dir, &["cat-file", "blob", oid])?;
    Ok(Some(CommittedFile {
        bytes: blob.stdout,
        executable: mode == "100755",
    }))
}

/// Stages every change of the working tree (`git add -A`), so that what `codebase check` reads
/// from the index is what is on disk.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn stage_all(dir: &Path) -> Result<(), GitError> {
    checked(dir, &["add", "-A"]).map(drop)
}

/// Puts the index back to `HEAD` (`git reset -q`) and leaves the working tree as it is.
///
/// # Errors
///
/// `git` is missing or fails.
pub fn unstage_all(dir: &Path) -> Result<(), GitError> {
    checked(dir, &["reset", "-q"]).map(drop)
}
