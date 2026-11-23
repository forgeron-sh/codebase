//! Fetching a directory of a repository at a tag or branch (DEC-0015, DEC-0046): a shallow
//! fetch into a temporary bare repository, then the tree of the directory is listed and its
//! blobs are read, all through the `git` command line. Layers come from here.
//!
//! One clone is made per repository and reference, however many directories are asked for, and
//! the temporary directories are removed when the [`Fetcher`] is dropped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{BlobReader, GitError, GitErrorKind, git};

/// A directory of a repository at a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedTree {
    /// The commit the reference pointed at.
    pub commit: String,
    /// The git tree id of the directory (of the whole repository when no directory is given).
    pub tree: String,
    /// The regular files of the directory, by `/` path relative to it.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// A temporary bare repository, removed when dropped.
struct Clone {
    dir: PathBuf,
    commit: String,
}

impl Drop for Clone {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// Fetches directories of git repositories.
#[derive(Default)]
pub struct Fetcher {
    clones: BTreeMap<(String, String), Clone>,
}

fn failed(message: String) -> GitError {
    GitError {
        kind: GitErrorKind::Failed,
        message,
    }
}

/// Runs `git` in `dir` and returns its standard output without the final newline.
fn run(dir: &Path, args: &[&str]) -> Result<String, GitError> {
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
                failed(format!("cannot run `git`: {error}"))
            }
        })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("git failed");
        Err(failed(first.to_owned()))
    }
}

/// Runs `git` outside any repository and returns its standard output.
pub(crate) fn run_bytes(args: &[&str], stdin: Stdio) -> Result<Vec<u8>, GitError> {
    let output = git(&std::env::temp_dir())
        .args(args)
        .stdin(stdin)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                GitError {
                    kind: GitErrorKind::NotInstalled,
                    message: "`git` is not installed or not on the PATH".to_owned(),
                }
            } else {
                failed(format!("cannot run `git`: {error}"))
            }
        })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("git failed");
        Err(failed(first.to_owned()))
    }
}

impl Fetcher {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn clone_of(&mut self, url: &str, reference: Option<&str>) -> Result<&Clone, GitError> {
        let key = (url.to_owned(), reference.unwrap_or("").to_owned());
        if !self.clones.contains_key(&key) {
            let clone = Self::fetch_into_temp(url, reference)?;
            self.clones.insert(key.clone(), clone);
        }
        self.clones
            .get(&key)
            .ok_or_else(|| failed("the clone is gone".to_owned()))
    }

    fn fetch_into_temp(url: &str, reference: Option<&str>) -> Result<Clone, GitError> {
        let what = reference.unwrap_or("HEAD");
        if url.starts_with('-') || what.starts_with('-') {
            return Err(failed(format!(
                "`{url}` at `{what}` is not a repository and a reference"
            )));
        }
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-fetch-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)
            .map_err(|error| failed(format!("cannot create `{}`: {error}", dir.display())))?;
        // From here on the directory is removed when `clone` is dropped, on error too.
        let mut clone = Clone {
            dir: dir.clone(),
            commit: String::new(),
        };
        run(&dir, &["init", "-q", "--bare"])?;
        run(
            &dir,
            &["fetch", "-q", "--depth", "1", "--no-tags", url, what],
        )
        .map_err(|error| {
            failed(format!(
                "cannot fetch `{what}` from `{url}`: {}",
                error.message
            ))
        })?;
        clone.commit = run(&dir, &["rev-parse", "FETCH_HEAD^{commit}"])?;
        Ok(clone)
    }

    /// Fetches `subdir` (the whole repository when `None`) of the repository at `url`, at
    /// `reference` (the default branch when `None`).
    ///
    /// # Errors
    ///
    /// `git` is missing, the repository or the reference cannot be fetched, or the directory
    /// is not in it.
    pub fn fetch(
        &mut self,
        url: &str,
        reference: Option<&str>,
        subdir: Option<&str>,
    ) -> Result<FetchedTree, GitError> {
        let what = reference.unwrap_or("HEAD").to_owned();
        let clone = self.clone_of(url, reference)?;
        let tree_ish = match subdir
            .map(|s| s.trim_matches('/'))
            .filter(|s| !s.is_empty())
        {
            Some(dir) => {
                let spec = format!("FETCH_HEAD:{dir}");
                let missing =
                    || failed(format!("`{dir}` is not a directory of `{what}` in `{url}`"));
                let tree = run(&clone.dir, &["rev-parse", "--verify", "-q", &spec])
                    .map_err(|_| missing())?;
                if run(&clone.dir, &["cat-file", "-t", &tree])? != "tree" {
                    return Err(missing());
                }
                tree
            }
            None => run(&clone.dir, &["rev-parse", "FETCH_HEAD^{tree}"])?,
        };
        let listing = git(&clone.dir)
            .args(["ls-tree", "-r", "-z", &tree_ish])
            .stdin(Stdio::null())
            .output()
            .map_err(|error| failed(format!("cannot run `git ls-tree`: {error}")))?;
        if !listing.status.success() {
            return Err(failed(format!(
                "`git ls-tree` failed: {}",
                String::from_utf8_lossy(&listing.stderr).trim()
            )));
        }
        let mut reader = BlobReader::spawn(&clone.dir)
            .map_err(|error| failed(format!("cannot start `git cat-file`: {error}")))?;
        let mut files = BTreeMap::new();
        for record in listing
            .stdout
            .split(|byte| *byte == 0)
            .filter(|r| !r.is_empty())
        {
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
            let bytes = reader
                .read(oid)
                .map_err(|error| failed(format!("cannot read `{path}`: {error}")))?
                .ok_or_else(|| failed(format!("the blob of `{path}` is missing")))?;
            files.insert(path.to_owned(), bytes);
        }
        Ok(FetchedTree {
            commit: clone.commit.clone(),
            tree: tree_ish,
            files,
        })
    }
}
