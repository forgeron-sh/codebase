//! The files of the repository as a key reads them: those git lists as tracked or untracked and
//! not ignored (design/06 section 8), each stat and hashed at most once.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use codebase_cache::key::{Hasher, Sum};
use codebase_vcs::{GitError, list_files};

/// The mode of a submodule in the index: its files are not the repository's.
const GITLINK: u32 = 0o160_000;
/// The mode of a symbolic link in the index.
#[cfg(not(unix))]
const SYMLINK: u32 = 0o120_000;
/// The mode of an executable file in the index.
#[cfg(not(unix))]
const EXECUTABLE: u32 = 0o100_755;

/// What a path is on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stat {
    /// Listed by git (a tracked file that was deleted) but not there.
    Missing,
    File {
        executable: bool,
        digest: Sum,
    },
    /// A symbolic link and its target as written; never followed.
    Link {
        target: String,
    },
    /// A directory or a special file where a file is listed.
    Other,
    /// A submodule (a gitlink of the index): its files are not the repository's, and its commit
    /// is not read by schema 1, so a key cannot hold it.
    Submodule,
    /// It exists but cannot be read.
    Unreadable(String),
}

/// The files of a repository.
pub(crate) trait Tree {
    /// The paths git lists, sorted, `/` separated.
    fn files(&self) -> &[String];
    /// What `path` is now. A file is read once, whatever the number of tasks that select it.
    fn stat(&self, path: &str) -> Stat;
    /// The submodule that `prefix` is, or passes through: what is under it is not listed.
    fn submodule_under(&self, _prefix: &str) -> Option<String> {
        None
    }
}

/// The files of a directory on the disk.
pub(crate) struct DiskTree {
    root: PathBuf,
    listed: Vec<String>,
    /// The listed names that are not valid UTF-8 (shown with U+FFFD), and the submodules.
    non_utf8: HashSet<String>,
    submodules: HashSet<String>,
    /// The index modes: the executable bit and the links of a system that has neither on disk.
    #[cfg(not(unix))]
    modes: HashMap<String, u32>,
    seen: RefCell<HashMap<String, Stat>>,
    #[cfg(test)]
    reads: std::cell::Cell<usize>,
}

impl DiskTree {
    /// The files `git` lists in `root`, submodules (gitlinks) included.
    pub(crate) fn open(root: &Path) -> Result<Self, GitError> {
        let mut listed = Vec::new();
        let mut non_utf8 = HashSet::new();
        let mut submodules = HashSet::new();
        #[cfg(not(unix))]
        let mut modes = HashMap::new();
        for file in list_files(root)? {
            if file.mode == Some(GITLINK) {
                submodules.insert(file.path.clone());
            }
            if file.non_utf8 {
                non_utf8.insert(file.path.clone());
            }
            #[cfg(not(unix))]
            if let Some(mode) = file.mode {
                modes.insert(file.path.clone(), mode);
            }
            listed.push(file.path);
        }
        Ok(Self {
            root: root.to_path_buf(),
            listed,
            non_utf8,
            submodules,
            #[cfg(not(unix))]
            modes,
            seen: RefCell::new(HashMap::new()),
            #[cfg(test)]
            reads: std::cell::Cell::new(0),
        })
    }

    fn read(&self, path: &str) -> Stat {
        if self.submodules.contains(path) {
            return Stat::Submodule;
        }
        if self.non_utf8.contains(path) {
            return Stat::Unreadable("its name is not valid UTF-8".to_owned());
        }
        let full = self.root.join(path);
        let meta = match fs::symlink_metadata(&full) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return Stat::Missing,
            Err(error) => return Stat::Unreadable(error.to_string()),
        };
        if meta.file_type().is_symlink() {
            return match fs::read_link(&full) {
                Ok(target) => match target.to_str() {
                    Some(target) => Stat::Link {
                        target: target.to_owned(),
                    },
                    None => {
                        Stat::Unreadable("the target of the link is not valid UTF-8".to_owned())
                    }
                },
                Err(error) => Stat::Unreadable(error.to_string()),
            };
        }
        if !meta.is_file() {
            return Stat::Other;
        }
        #[cfg(not(unix))]
        if self.modes.get(path) == Some(&SYMLINK) {
            // A checkout that cannot make links (Windows) writes the target as a file.
            return match fs::read_to_string(&full) {
                Ok(target) => Stat::Link {
                    target: target.trim_end_matches(['\r', '\n']).to_owned(),
                },
                Err(error) => Stat::Unreadable(error.to_string()),
            };
        }
        let digest = match hash_file(&full) {
            Ok(digest) => digest,
            Err(error) => return Stat::Unreadable(error.to_string()),
        };
        Stat::File {
            executable: self.executable(&meta, path),
            digest,
        }
    }

    /// The executable bit: the disk's where it has one, the index's elsewhere (Windows).
    #[cfg(unix)]
    fn executable(&self, meta: &fs::Metadata, _path: &str) -> bool {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o100 != 0
    }

    #[cfg(not(unix))]
    fn executable(&self, _meta: &fs::Metadata, path: &str) -> bool {
        self.modes.get(path) == Some(&EXECUTABLE)
    }

    #[cfg(test)]
    pub(crate) fn reads(&self) -> usize {
        self.reads.get()
    }
}

/// The SHA-256 of a file, read in blocks.
fn hash_file(path: &Path) -> std::io::Result<Sum> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Hasher::new();
    let mut block = vec![0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut block)?;
        let Some(read) = block.get(..n).filter(|read| !read.is_empty()) else {
            break;
        };
        hasher.update(read);
    }
    Ok(hasher.finish())
}

impl Tree for DiskTree {
    fn files(&self) -> &[String] {
        &self.listed
    }

    fn stat(&self, path: &str) -> Stat {
        if let Some(known) = self.seen.borrow().get(path) {
            return known.clone();
        }
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let stat = self.read(path);
        self.seen.borrow_mut().insert(path.to_owned(), stat.clone());
        stat
    }

    fn submodule_under(&self, prefix: &str) -> Option<String> {
        self.submodules
            .iter()
            .filter(|path| {
                prefix == path.as_str()
                    || prefix
                        .strip_prefix(path.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .min()
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .status();
        assert!(status.is_ok_and(|s| s.success()), "git {args:?}");
    }

    fn repository(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tree-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        fs::create_dir_all(dir.join("a")).unwrap();
        git(&dir, &["init", "-q"]);
        fs::write(dir.join("a/x.txt"), "x\n").unwrap();
        fs::write(dir.join("a/y.txt"), "y\n").unwrap();
        fs::write(dir.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(dir.join("ignored.txt"), "no\n").unwrap();
        git(&dir, &["add", "-A"]);
        dir
    }

    #[test]
    fn a_file_is_read_once_however_many_tasks_ask_for_it() {
        let dir = repository("once");
        let tree = DiskTree::open(&dir).unwrap();
        assert_eq!(tree.files(), [".gitignore", "a/x.txt", "a/y.txt"]);
        let first = tree.stat("a/x.txt");
        for _ in 0..5 {
            assert_eq!(tree.stat("a/x.txt"), first);
        }
        assert_eq!(tree.reads(), 1);
        tree.stat("a/y.txt");
        tree.stat("nothing.txt");
        tree.stat("nothing.txt");
        assert_eq!(tree.reads(), 3);
        assert_eq!(tree.stat("nothing.txt"), Stat::Missing);
        assert_eq!(
            first,
            Stat::File {
                executable: false,
                digest: Sum::of(b"x\n")
            }
        );
        drop(fs::remove_dir_all(dir));
    }

    #[test]
    fn a_directory_where_a_file_is_listed_is_not_a_file() {
        let dir = repository("other");
        fs::remove_file(dir.join("a/x.txt")).unwrap();
        fs::create_dir(dir.join("a/x.txt")).unwrap();
        let tree = DiskTree::open(&dir).unwrap();
        assert_eq!(tree.stat("a/x.txt"), Stat::Other);
        drop(fs::remove_dir_all(dir));
    }
}
