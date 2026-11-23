//! Whether a working tree has changes (`git status --porcelain`, DEC-0046).

use std::path::Path;
use std::process::Stdio;

use crate::{GitError, GitErrorKind, git};

/// The entries of `git status --porcelain` for the repository that contains `dir`: a change to
/// a tracked file (`" M path"`) or an untracked file that is not ignored (`"?? path"`), one
/// per file, in git's order. Empty when the work tree is clean.
///
/// # Errors
///
/// `git` is missing (`GitErrorKind::NotInstalled`), `dir` is not in a repository
/// (`GitErrorKind::NotARepository`), or `git` fails.
pub fn dirty_paths(dir: &Path) -> Result<Vec<String>, GitError> {
    let output = git(dir)
        .args(["status", "--porcelain", "--untracked-files=all"])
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
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr.lines().next().unwrap_or("git failed").trim();
        return Err(if first.contains("not a git repository") {
            GitError {
                kind: GitErrorKind::NotARepository,
                message: format!("`{}` is not inside a git repository", dir.display()),
            }
        } else {
            GitError {
                kind: GitErrorKind::Failed,
                message: format!("`git status` failed: {first}"),
            }
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}
