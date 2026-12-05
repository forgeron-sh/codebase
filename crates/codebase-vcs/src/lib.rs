//! Git index reads: the [`FileSource`] of the model over a git repository.
//!
//! The `git` command line does the work (DEC-0046, spike TC-05): `git ls-files -s -z` lists
//! the tracked files with their blob ids in one call, and one long-lived `git cat-file
//! --batch` reads the blobs. The files are those of the index, not of the working tree:
//! untracked and ignored files are not part of the repository, a sparse checkout lists
//! the files it left out of the working tree and reads them from the object database, and
//! an unstaged edit is not seen. [`GitSource::at_commit`] reads the tree of a commit the same
//! way, with no checkout (`--affected`, MIS-0039). This is the only crate that starts `git`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use codebase_model::{FileSource, SourceError};

mod fetch;
mod files;
mod history;
mod hooks;
mod listing;
mod staging;
mod status;
mod tags;
mod worktree;

pub use fetch::{FetchedTree, Fetcher};
pub use files::{ListedFile, list_files};
pub use history::{changed_paths, commit_of, is_shallow, merge_base};
pub use hooks::{HooksLocation, hooks_location};
pub use listing::{Listed, list_paths};
pub use staging::{
    add_paths, checkout_all, checkout_index, diff_files, git_path, staged_existing, unstaged_paths,
};
pub use status::dirty_paths;
pub use tags::{LS_REMOTE_LOW_SPEED_SECONDS, Tag, list_tag_names, list_tags};
pub use worktree::{
    CommittedFile, file_at, head_branch, head_commit, head_sha, stage_all, unstage_all,
};

/// Why a repository cannot be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitErrorKind {
    /// `git` is not installed, or not on the `PATH`.
    NotInstalled,
    /// The directory is not inside a git repository.
    NotARepository,
    /// Any other failure of `git`.
    Failed,
}

/// An error of [`GitSource::open`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitError {
    pub kind: GitErrorKind,
    pub message: String,
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for GitError {}

/// The tracked files of a git repository, as read from its index.
pub struct GitSource {
    dir: std::path::PathBuf,
    /// Path to blob id, for the regular files of the index.
    entries: BTreeMap<String, String>,
    reader: Mutex<Option<BlobReader>>,
}

/// A `git` command with a configuration that does not depend on the machine.
pub(crate) fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0");
    command
}

impl GitSource {
    /// Opens the repository that contains `dir` and reads its index. The paths of the
    /// source are relative to `dir`.
    ///
    /// # Errors
    ///
    /// `git` is missing, `dir` is not in a repository, or `git` fails.
    pub fn open(dir: &Path) -> Result<Self, GitError> {
        let output = git(dir)
            .args(["ls-files", "-s", "-z"])
            .stdin(Stdio::null())
            .output()
            .map_err(|error| {
                let installed = error.kind() != std::io::ErrorKind::NotFound;
                GitError {
                    kind: if installed {
                        GitErrorKind::Failed
                    } else {
                        GitErrorKind::NotInstalled
                    },
                    message: if installed {
                        format!("cannot run `git`: {error}")
                    } else {
                        "`git` is not installed or not on the PATH".to_owned()
                    },
                }
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let first = stderr.lines().next().unwrap_or("git failed").trim();
            let kind = if first.contains("not a git repository") {
                GitErrorKind::NotARepository
            } else {
                GitErrorKind::Failed
            };
            let message = match kind {
                GitErrorKind::NotARepository => {
                    format!("`{}` is not inside a git repository", dir.display())
                }
                GitErrorKind::NotInstalled | GitErrorKind::Failed => {
                    format!("`git ls-files` failed: {first}")
                }
            };
            return Err(GitError { kind, message });
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            entries: parse_index(&output.stdout),
            reader: Mutex::new(None),
        })
    }
}

impl GitSource {
    /// The regular files of the tree of `commit` (`git ls-tree -r -z`) under `dir`, read from
    /// the object database: no checkout, the working tree and the index are not looked at. The
    /// paths are relative to `dir`, as for [`GitSource::open`]: when `dir` is a subdirectory of
    /// the repository (`git rev-parse --show-prefix`), only the files under it are listed.
    ///
    /// # Errors
    ///
    /// `git` is missing or fails, or `commit` is not a commit of the repository.
    pub fn at_commit(dir: &Path, commit: &str) -> Result<Self, GitError> {
        let prefix = history::prefix(dir)?;
        let output = git(dir)
            .args(["ls-tree", "-r", "-z", "--full-tree", commit])
            .stdin(Stdio::null())
            .output()
            .map_err(|error| GitError {
                kind: if error.kind() == std::io::ErrorKind::NotFound {
                    GitErrorKind::NotInstalled
                } else {
                    GitErrorKind::Failed
                },
                message: format!("cannot run `git`: {error}"),
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let first = stderr.lines().next().unwrap_or("git failed").trim();
            return Err(GitError {
                kind: GitErrorKind::Failed,
                message: format!("`git ls-tree` failed: {first}"),
            });
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            entries: under(parse_tree(&output.stdout), &prefix),
            reader: Mutex::new(None),
        })
    }

    /// The files staged for the next commit (added, copied, modified, renamed, type-changed
    /// or deleted), relative to the directory the source was opened in, sorted. A rename is
    /// a deletion and an addition.
    ///
    /// # Errors
    ///
    /// `git` cannot be run or fails.
    pub fn staged_files(&self) -> Result<Vec<String>, GitError> {
        let output = git(&self.dir)
            .args([
                "diff",
                "--cached",
                "--name-only",
                "--relative",
                "--no-renames",
                "--diff-filter=ACMRTD",
                "-z",
            ])
            .stdin(Stdio::null())
            .output()
            .map_err(|error| GitError {
                kind: GitErrorKind::Failed,
                message: format!("cannot run `git`: {error}"),
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let first = stderr.lines().next().unwrap_or("git failed").trim();
            return Err(GitError {
                kind: GitErrorKind::Failed,
                message: format!("`git diff --cached` failed: {first}"),
            });
        }
        let mut files: Vec<String> = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect();
        files.sort();
        files.dedup();
        Ok(files)
    }
}

/// The regular files of `git ls-files -s -z`: stage 0 (stage 2, "ours", for a path in
/// conflict), modes 100644 and 100755. Symbolic links and submodules are not files.
fn parse_index(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut entries: BTreeMap<String, (u8, String)> = BTreeMap::new();
    for record in bytes.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text = String::from_utf8_lossy(record);
        let Some((meta, path)) = text.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split(' ');
        let (Some(mode), Some(oid), Some(stage)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if mode != "100644" && mode != "100755" {
            continue;
        }
        let stage: u8 = stage.parse().unwrap_or(0);
        if stage != 0 && stage != 2 {
            continue;
        }
        entries
            .entry(path.to_owned())
            .and_modify(|current| {
                if stage == 0 {
                    *current = (stage, oid.to_owned());
                }
            })
            .or_insert((stage, oid.to_owned()));
    }
    entries
        .into_iter()
        .map(|(path, (_, oid))| (path, oid))
        .collect()
}

/// The entries whose path is under `prefix` (empty, or ending with `/`), with it stripped.
fn under(entries: BTreeMap<String, String>, prefix: &str) -> BTreeMap<String, String> {
    entries
        .into_iter()
        .filter_map(|(path, oid)| {
            path.strip_prefix(prefix)
                .filter(|rest| !rest.is_empty())
                .map(|rest| (rest.to_owned(), oid))
        })
        .collect()
}

/// The regular files of `git ls-tree -r -z`: `<mode> blob <oid>\t<path>`, modes 100644 and
/// 100755. Symbolic links and submodules are not files.
fn parse_tree(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for record in bytes.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text = String::from_utf8_lossy(record);
        let Some((meta, path)) = text.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split(' ');
        let (Some(mode), Some(kind), Some(oid)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if kind != "blob" || (mode != "100644" && mode != "100755") {
            continue;
        }
        entries.insert(path.to_owned(), oid.to_owned());
    }
    entries
}

impl FileSource for GitSource {
    fn files(&self) -> Result<Vec<String>, SourceError> {
        Ok(self.entries.keys().cloned().collect())
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        let oid = self
            .entries
            .get(path)
            .ok_or_else(|| SourceError::not_found(path))?;
        let mut guard = self
            .reader
            .lock()
            .map_err(|_| SourceError::new("the git reader is poisoned"))?;
        if guard.is_none() {
            *guard = Some(BlobReader::spawn(&self.dir).map_err(|error| {
                SourceError::new(format!("cannot start `git cat-file`: {error}"))
            })?);
        }
        let reader = guard
            .as_mut()
            .ok_or_else(|| SourceError::new("the git reader is not running"))?;
        match reader.read(oid) {
            Ok(Some(bytes)) => Ok(bytes),
            Ok(None) => Err(SourceError::new(format!(
                "the blob of `{path}` is missing from the repository"
            ))),
            Err(error) => {
                // The process is in an unknown state: start a new one next time.
                *guard = None;
                Err(SourceError::new(format!("cannot read `{path}`: {error}")))
            }
        }
    }
}

/// A running `git cat-file --batch`: write a blob id, read its content.
struct BlobReader {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl BlobReader {
    pub(crate) fn spawn(dir: &Path) -> std::io::Result<Self> {
        let mut child = git(dir)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let missing = || std::io::Error::other("no pipe to `git cat-file`");
        let stdin = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    /// The content of the blob, `None` when git does not have it.
    pub(crate) fn read(&mut self, oid: &str) -> std::io::Result<Option<Vec<u8>>> {
        self.stdin.write_all(oid.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;
        let mut header = String::new();
        if self.stdout.read_line(&mut header)? == 0 {
            return Err(std::io::Error::other("`git cat-file` ended early"));
        }
        // `<oid> <type> <size>` or `<oid> missing`.
        let mut fields = header.split_whitespace();
        let (_, kind) = (fields.next(), fields.next());
        if kind == Some("missing") {
            return Ok(None);
        }
        let size: usize = fields.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
            std::io::Error::other(format!("unexpected reply `{}`", header.trim()))
        })?;
        let mut content = vec![0; size];
        self.stdout.read_exact(&mut content)?;
        let mut newline = [0; 1];
        self.stdout.read_exact(&mut newline)?;
        Ok(Some(content))
    }
}

impl Drop for BlobReader {
    fn drop(&mut self) {
        // Closing the pipe ends `git cat-file`; kill it anyway so that no process lingers.
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_index, parse_tree, under};

    #[test]
    fn the_files_under_a_prefix() {
        let listing = [
            "100644 blob a\ta.txt",
            "100644 blob b\tws/b.txt",
            "100644 blob c\twsx/c.txt",
        ]
        .map(|record| format!("{record}\u{0}"))
        .concat();
        let all = parse_tree(listing.as_bytes());
        let ws = under(all.clone(), "ws/");
        let paths: Vec<&str> = ws.keys().map(String::as_str).collect();
        assert_eq!(paths, ["b.txt"]);
        assert_eq!(under(all, "").len(), 3);
    }

    #[test]
    fn the_tree_listing() {
        let records = [
            "100644 blob aaaa\ta.txt",
            "100755 blob bbbb\tdir/run.sh",
            "120000 blob cccc\tlink",
            "160000 commit dddd\tsub",
            "100644 blob f0\twith space.txt",
        ];
        let listing = records.map(|record| format!("{record}\u{0}")).concat();
        let entries = parse_tree(listing.as_bytes());
        let paths: Vec<&str> = entries.keys().map(String::as_str).collect();
        assert_eq!(paths, ["a.txt", "dir/run.sh", "with space.txt"]);
        assert_eq!(entries.get("dir/run.sh").map(String::as_str), Some("bbbb"));
    }

    #[test]
    fn the_index_listing() {
        let records = [
            "100644 aaaa 0\ta.txt",
            "100755 bbbb 0\tdir/run.sh",
            "120000 cccc 0\tlink",
            "160000 dddd 0\tsub",
            "100644 e1 1\tconflict",
            "100644 e2 2\tconflict",
            "100644 e3 3\tconflict",
            "100644 f0 0\twith space.txt",
        ];
        let listing = records.map(|record| format!("{record}\u{0}")).concat();
        let entries = parse_index(listing.as_bytes());
        let paths: Vec<&str> = entries.keys().map(String::as_str).collect();
        assert_eq!(paths, ["a.txt", "conflict", "dir/run.sh", "with space.txt"]);
        assert_eq!(entries.get("conflict").map(String::as_str), Some("e2"));
    }
}
