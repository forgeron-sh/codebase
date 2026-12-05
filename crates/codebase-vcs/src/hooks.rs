//! Where git runs hooks from (MIS-0090, DEC-0068): the output of `git rev-parse --git-path
//! hooks`, which follows `core.hooksPath` and is shared by the linked worktrees of a repository.

use std::path::{Path, PathBuf};

use crate::worktree::{failed, run};
use crate::{GitError, GitErrorKind};

/// The directory git runs hooks from, and the `core.hooksPath` that led to it, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HooksLocation {
    /// Absolute: the working tree root joined with what git printed when it was relative.
    pub dir: PathBuf,
    /// `core.hooksPath` as configured (not resolved), when set.
    pub hooks_path: Option<String>,
}

fn not_a_repository(dir: &Path, stderr: &[u8]) -> GitError {
    let text = String::from_utf8_lossy(stderr);
    let first = text.lines().next().unwrap_or("git failed").trim();
    if first.contains("not a git repository") {
        GitError {
            kind: GitErrorKind::NotARepository,
            message: format!("`{}` is not inside a git repository", dir.display()),
        }
    } else {
        GitError {
            kind: GitErrorKind::Failed,
            message: format!("`git rev-parse` failed: {first}"),
        }
    }
}

/// The hooks directory of the repository that contains `dir`, found from the root of its
/// working tree (`git rev-parse --git-path hooks`, run there).
///
/// # Errors
///
/// `git` is missing or fails, or `dir` is not in a repository with a working tree.
pub fn hooks_location(dir: &Path) -> Result<HooksLocation, GitError> {
    let top = run(dir, &["rev-parse", "--show-toplevel"])?;
    if !top.status.success() {
        return Err(not_a_repository(dir, &top.stderr));
    }
    let root = PathBuf::from(String::from_utf8_lossy(&top.stdout).trim());
    let path = run(&root, &["rev-parse", "--git-path", "hooks"])?;
    if !path.status.success() {
        return Err(failed("rev-parse --git-path hooks", &path));
    }
    let printed = PathBuf::from(String::from_utf8_lossy(&path.stdout).trim());
    let configured = run(&root, &["config", "--get", "core.hooksPath"])?;
    // Exit 1: the key is not set. Anything else is a failure of git.
    let hooks_path = if configured.status.success() {
        Some(
            String::from_utf8_lossy(&configured.stdout)
                .trim()
                .to_owned(),
        )
        .filter(|value| !value.is_empty())
    } else if configured.status.code() == Some(1) {
        None
    } else {
        return Err(failed("config --get core.hooksPath", &configured));
    };
    Ok(HooksLocation {
        dir: if printed.is_absolute() {
            printed
        } else {
            root.join(printed)
        },
        hooks_path,
    })
}
