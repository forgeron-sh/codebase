//! The files of a working tree with the modes of the index (the task key, MIS-0054, `design/06`
//! section 8): the tracked files and the untracked files that are not ignored, and for a
//! tracked one the mode git recorded. On Windows the disk has no executable bit; the index has.

use std::path::Path;
use std::process::Stdio;

use crate::{GitError, GitErrorKind, git};

/// A file of the working tree as git lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedFile {
    /// Relative to the directory listed, `/` separated.
    pub path: String,
    /// The mode of the index (`0o100644`, `0o100755`, `0o120000` for a link, `0o160000` for a
    /// submodule); `None` for an untracked file.
    pub mode: Option<u32>,
    /// The name is not valid UTF-8: `path` is then the name with U+FFFD for each invalid byte,
    /// which names no file, and a reader must not take it for one.
    pub non_utf8: bool,
}

/// `bytes` as text, and whether it was valid UTF-8.
fn text(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), false),
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
    }
}

fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>, GitError> {
    let output = git(dir)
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
        })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first = stderr.lines().next().unwrap_or("git failed").trim();
    Err(if first.contains("not a git repository") {
        GitError {
            kind: GitErrorKind::NotARepository,
            message: format!("`{}` is not inside a git repository", dir.display()),
        }
    } else {
        GitError {
            kind: GitErrorKind::Failed,
            message: format!("`git {}` failed: {first}", args.join(" ")),
        }
    })
}

/// The mode and the path of an entry of `git ls-files -s -z`: `<mode> <object> <stage>\t<path>`.
fn staged(entry: &[u8]) -> Option<(u32, String, bool)> {
    let tab = entry.iter().position(|byte| *byte == b'\t')?;
    let info = String::from_utf8_lossy(entry.get(..tab)?).into_owned();
    let mode = u32::from_str_radix(info.split(' ').next()?, 8).ok()?;
    let (path, non_utf8) = text(entry.get(tab + 1..)?);
    Some((mode, path, non_utf8))
}

/// The tracked files and the untracked files that are not ignored of the working tree at
/// `dir`, relative to `dir`, sorted by their bytes, each once, with the mode of the index for a
/// tracked file. A tracked file that is missing from the disk is still listed. `.git/` and the
/// ignored files are not.
///
/// # Errors
///
/// `git` is missing (`NotInstalled`), `dir` is not in a repository (`NotARepository`), or `git`
/// fails.
pub fn list_files(dir: &Path) -> Result<Vec<ListedFile>, GitError> {
    let mut files: Vec<ListedFile> = Vec::new();
    for entry in run(dir, &["ls-files", "-z", "--stage"])?
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
    {
        if let Some((mode, path, non_utf8)) = staged(entry) {
            files.push(ListedFile {
                path,
                mode: Some(mode),
                non_utf8,
            });
        }
    }
    for path in run(dir, &["ls-files", "-z", "--others", "--exclude-standard"])?
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let (path, non_utf8) = text(path);
        files.push(ListedFile {
            path,
            mode: None,
            non_utf8,
        });
    }
    // The stages of a conflict list a path up to three times: the first one.
    files.sort_by(|a, b| a.path.cmp(&b.path));
    // The flag moves only between entries with the same lossy path.
    files.dedup_by(|later, first| {
        if later.path == first.path {
            first.non_utf8 |= later.non_utf8;
            true
        } else {
            false
        }
    });
    Ok(files)
}
