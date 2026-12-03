//! The paths of a working tree that observe looks at (`codebase run --observe`, MIS-0042): the
//! tracked files and the untracked files that are not ignored, the universe of `design/06`
//! section 8. The ignored directories (`target/`, `node_modules/`) and `.git/` are never listed.

use std::io::Read;
use std::path::Path;
use std::process::Stdio;

use crate::{GitError, GitErrorKind, git};

/// What [`list_paths`] read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The paths, relative to the directory, each followed by a NUL byte, in git's order (a
    /// path may come twice: the stages of a conflict).
    pub bytes: Vec<u8>,
    /// False when the listing was longer than the bytes asked for: git was stopped, and
    /// `bytes` holds the first ones only.
    pub complete: bool,
}

/// The tracked files and the untracked files that are not ignored of the working tree at `dir`,
/// with `git ls-files -z --cached --others --exclude-standard`, run there: the paths are
/// relative to `dir`. Reading stops past `max_bytes` (the listing is then not complete), so
/// that a huge repository cannot fill the memory.
///
/// # Errors
///
/// `git` is missing (`NotInstalled`), `dir` is not in a repository (`NotARepository`), or
/// `git` fails, a bare repository or a `.git` directory included (`Failed`).
pub fn list_paths(dir: &Path, max_bytes: u64) -> Result<Listed, GitError> {
    let mut child = git(dir)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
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
        })?;
    let mut bytes = Vec::new();
    let mut complete = true;
    if let Some(stdout) = child.stdout.take() {
        // One byte more than asked for says whether there was more.
        let limit = max_bytes.saturating_add(1);
        let read = stdout.take(limit).read_to_end(&mut bytes);
        if let Err(error) = read {
            child.kill().ok();
            child.wait().ok();
            return Err(GitError {
                kind: GitErrorKind::Failed,
                message: format!("cannot read the output of `git ls-files`: {error}"),
            });
        }
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes {
            complete = false;
            bytes.truncate(usize::try_from(max_bytes).unwrap_or(usize::MAX));
            child.kill().ok();
            child.wait().ok();
            return Ok(Listed { bytes, complete });
        }
    }
    let mut stderr = Vec::new();
    if let Some(mut pipe) = child.stderr.take() {
        pipe.read_to_end(&mut stderr).ok();
    }
    let status = child.wait().map_err(|error| GitError {
        kind: GitErrorKind::Failed,
        message: format!("cannot wait for `git ls-files`: {error}"),
    })?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr);
        let first = stderr.lines().next().unwrap_or("git failed").trim();
        return Err(if first.contains("not a git repository") {
            GitError {
                kind: GitErrorKind::NotARepository,
                message: format!("`{}` is not inside a git repository", dir.display()),
            }
        } else {
            GitError {
                kind: GitErrorKind::Failed,
                message: format!("`git ls-files` failed: {first}"),
            }
        });
    }
    Ok(Listed { bytes, complete })
}
