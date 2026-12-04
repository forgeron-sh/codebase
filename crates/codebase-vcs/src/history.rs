//! What `--affected` reads from `git` (MIS-0039, DEC-0046): whether the clone is shallow, the
//! commit a revision names, the merge base of two commits, and the paths a change touches,
//! from the merge base to the working tree. Every path is printed with `-z`.

use std::path::Path;
use std::process::{Output, Stdio};

use crate::{GitError, GitErrorKind, git};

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

fn failed(args: &[&str], output: &Output) -> GitError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first = stderr.lines().next().unwrap_or("git failed").trim();
    let kind = if first.contains("not a git repository") {
        GitErrorKind::NotARepository
    } else {
        GitErrorKind::Failed
    };
    GitError {
        kind,
        message: format!("`git {}` failed: {first}", args.join(" ")),
    }
}

fn checked(dir: &Path, args: &[&str]) -> Result<Output, GitError> {
    let output = run(dir, args)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed(args, &output))
    }
}

/// Whether the repository that contains `dir` is a shallow clone
/// (`git rev-parse --is-shallow-repository`, git 2.15 and later).
///
/// # Errors
///
/// `git` is missing or fails, or `dir` is not in a repository.
pub fn is_shallow(dir: &Path) -> Result<bool, GitError> {
    let output = checked(dir, &["rev-parse", "--is-shallow-repository"])?;
    Ok(String::from_utf8_lossy(&output.stdout).trim() == "true")
}

/// The full id of the commit `rev` names (`git rev-parse --verify --quiet <rev>^{commit}`), or
/// `None` when it names no commit of the repository. A revision that starts with `-`, which
/// `git` would read as an option, names none.
///
/// # Errors
///
/// `git` is missing or cannot be run.
pub fn commit_of(dir: &Path, rev: &str) -> Result<Option<String>, GitError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Ok(None);
    }
    let spec = format!("{rev}^{{commit}}");
    let output = run(dir, &["rev-parse", "--verify", "--quiet", &spec])?;
    if !output.status.success() {
        return Ok(None);
    }
    let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok(if id.is_empty() { None } else { Some(id) })
}

/// The merge base of the commits `a` and `b` (`git merge-base`), or `None` when they have no
/// common ancestor in the history the repository holds.
///
/// # Errors
///
/// `git` is missing or fails for another reason than "no common ancestor".
pub fn merge_base(dir: &Path, a: &str, b: &str) -> Result<Option<String>, GitError> {
    let args = ["merge-base", a, b];
    let output = run(dir, &args)?;
    if output.status.success() {
        let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        return Ok(if id.is_empty() { None } else { Some(id) });
    }
    // Exit 1 with nothing on stderr: no common ancestor.
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(None);
    }
    Err(failed(&args, &output))
}

/// The path of `dir` inside its repository (`git rev-parse --show-prefix`): empty at the
/// root, `ws/` for the directory `ws`, always `/` separated and ending with `/`.
///
/// # Errors
///
/// `git` is missing or fails, or `dir` is not in a repository.
pub fn prefix(dir: &Path) -> Result<String, GitError> {
    let output = checked(dir, &["rev-parse", "--show-prefix"])?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned())
}

/// `path`, relative to the root of the repository, made relative to the directory at
/// `prefix`: stripped of it when it is under it, else led by one `../` per level of `prefix`.
fn relative(path: &str, prefix: &str) -> String {
    match path.strip_prefix(prefix) {
        Some(rest) => rest.to_owned(),
        None => {
            let levels = prefix.split('/').filter(|s| !s.is_empty()).count();
            format!("{}{path}", "../".repeat(levels))
        }
    }
}

/// The paths of a `-z` listing.
fn paths(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
}

/// The paths the change from the commit `base` to the working tree touches, in the whole
/// repository, relative to `dir` (the root of the workspace, which may be a subdirectory of
/// the repository: a path outside it starts with `../`), `/` separated, sorted by bytes, each
/// once: the union of the paths that differ between `base` and `HEAD`, between `HEAD` and the
/// index, between the index and the working tree, and the untracked files that are not
/// ignored. A rename is its old and its new path; a change of mode is a change.
///
/// # Errors
///
/// `git` is missing or one of its commands fails.
pub fn changed_paths(dir: &Path, base: &str) -> Result<Vec<String>, GitError> {
    let prefix = prefix(dir)?;
    let calls: [&[&str]; 4] = [
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            base,
            "HEAD",
            "--",
        ],
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
            "--",
        ],
        &["diff", "--name-only", "--no-renames", "-z", "--"],
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
            "--",
            ":/",
        ],
    ];
    let mut out = Vec::new();
    for args in calls {
        // `diff.relative` would print the paths relative to `dir`, and only those under it.
        let args = [&["-c", "diff.relative=false"][..], args].concat();
        let output = checked(dir, &args)?;
        out.extend(paths(&output.stdout).map(|path| relative(&path, &prefix)));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{paths, relative};

    #[test]
    fn paths_relative_to_a_workspace() {
        assert_eq!(relative("ws/src/x.ts", "ws/"), "src/x.ts");
        assert_eq!(relative("other/x.ts", "ws/"), "../other/x.ts");
        assert_eq!(relative("x.ts", "a/b/"), "../../x.ts");
        assert_eq!(relative("wsx/y", "ws/"), "../wsx/y");
        assert_eq!(relative("x.ts", ""), "x.ts");
    }

    #[test]
    fn a_z_listing() {
        let listed: Vec<String> = paths(b"a b\0dir/c\0\0").collect();
        assert_eq!(listed, ["a b", "dir/c"]);
    }
}
