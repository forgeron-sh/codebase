//! The files of the repository as a key reads them: those git lists as tracked or untracked and
//! not ignored (design/06 section 8), each stat and hashed at most once.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use codebase_cache::key::{Hasher, Sum};
use codebase_cache::stat::{Stamp, StatCache};
use codebase_vcs::{GitError, list_files};

use super::restore::Effect;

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
    /// The submodules (gitlinks), sorted, that an input whose literal start is `prefix` may
    /// reach: the one `prefix` is or passes through, and, when `wildcard`, the ones below the
    /// directory `prefix` starts in. What is under a submodule is not listed.
    fn submodules_reached(&self, _prefix: &str, _wildcard: bool) -> Vec<String> {
        Vec::new()
    }
}

/// The files of a directory on the disk.
pub(crate) struct DiskTree {
    root: PathBuf,
    listed: Vec<String>,
    /// The listed names that are not valid UTF-8 (shown with U+FFFD), and the submodules.
    non_utf8: HashSet<String>,
    submodules: HashSet<String>,
    /// The paths git tracks (the others are untracked files that are not ignored).
    tracked: HashSet<String>,
    /// The index modes: the executable bit and the links of a system that has neither on disk.
    #[cfg(not(unix))]
    modes: HashMap<String, u32>,
    seen: RefCell<HashMap<String, Stat>>,
    /// The digests of the files read in an earlier run, or an earlier tree of this one
    /// (MIS-0067): a digest is read from it only while the stat of the file is the same.
    stats: RefCell<StatCache>,
    /// The files whose digest the stat cache gave, and the ones that were read.
    trusted: Cell<usize>,
    hashed: Cell<usize>,
    #[cfg(test)]
    reads: Cell<usize>,
    /// The time the tests say it is, in nanoseconds since the epoch.
    #[cfg(test)]
    now: Cell<Option<i64>>,
}

/// The paths a restore may write or delete without git listing the files any differently:
/// none of them tells git what to ignore or how to treat a file.
fn changes_what_git_lists(path: &str) -> bool {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.starts_with(".git") || name == ".ignore"
}

/// The stat of a regular file, when the system gives the fields a digest is trusted under.
#[cfg(unix)]
fn stamp_of(meta: &fs::Metadata) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let ns = |seconds: i64, nanos: i64| seconds.saturating_mul(1_000_000_000).saturating_add(nanos);
    Some(Stamp {
        size: meta.size(),
        mtime_ns: ns(meta.mtime(), meta.mtime_nsec()),
        ctime_ns: ns(meta.ctime(), meta.ctime_nsec()),
        inode: meta.ino(),
        device: meta.dev(),
    })
}

/// No change time on the other systems: no digest is kept.
#[cfg(not(unix))]
fn stamp_of(_meta: &fs::Metadata) -> Option<Stamp> {
    None
}

/// Now, in nanoseconds since the epoch.
fn clock_ns() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_nanos()).ok())
        .unwrap_or(0)
}

impl DiskTree {
    /// The files `git` lists in `root`, submodules (gitlinks) included, with no memory of an
    /// earlier run.
    pub(crate) fn open(root: &Path) -> Result<Self, GitError> {
        Self::open_with(root, StatCache::new())
    }

    /// As [`open`](Self::open), a digest being read from `stats` while the stat of its file is
    /// the one it was recorded with.
    pub(crate) fn open_with(root: &Path, stats: StatCache) -> Result<Self, GitError> {
        let mut listed = Vec::new();
        let mut non_utf8 = HashSet::new();
        let mut submodules = HashSet::new();
        let mut tracked = HashSet::new();
        #[cfg(not(unix))]
        let mut modes = HashMap::new();
        for file in list_files(root)? {
            if file.mode == Some(GITLINK) {
                submodules.insert(file.path.clone());
            }
            if file.non_utf8 {
                non_utf8.insert(file.path.clone());
            }
            if file.mode.is_some() {
                tracked.insert(file.path.clone());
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
            tracked,
            #[cfg(not(unix))]
            modes,
            seen: RefCell::new(HashMap::new()),
            stats: RefCell::new(stats),
            trusted: Cell::new(0),
            hashed: Cell::new(0),
            #[cfg(test)]
            reads: Cell::new(0),
            #[cfg(test)]
            now: Cell::new(None),
        })
    }

    /// The stat cache and the listing, to keep them when the tree is let go.
    pub(crate) fn into_parts(self) -> (StatCache, Vec<String>, (usize, usize)) {
        let counts = (self.trusted.get(), self.hashed.get());
        (self.stats.into_inner(), self.listed, counts)
    }

    /// Forgets what each file was when it was read: the next key reads its stat again (the
    /// listing is kept).
    pub(crate) fn forget(&self) {
        self.seen.borrow_mut().clear();
    }

    /// Whether the listing is what `git` would list after `effect`, with no need to ask it: a
    /// restore wrote the paths it names and deleted the others (MIS-0067 C2).
    ///
    /// Only when every path written is listed already, or existed before and was not listed
    /// (so git ignores it), nothing listed was deleted and not written again, and no path is
    /// one that changes what git lists.
    pub(crate) fn listed_the_same_after(&self, effect: &Effect) -> bool {
        let listed = |path: &str| {
            self.listed
                .binary_search_by(|have| have.as_str().cmp(path))
                .is_ok()
        };
        if effect
            .deleted
            .iter()
            .chain(&effect.written)
            .any(|path| changes_what_git_lists(path))
        {
            return false;
        }
        let written: HashSet<&str> = effect.written.iter().map(String::as_str).collect();
        let deleted: HashSet<&str> = effect.deleted.iter().map(String::as_str).collect();
        effect
            .deleted
            .iter()
            .all(|path| !listed(path) || written.contains(path.as_str()))
            && effect
                .written
                .iter()
                .all(|path| listed(path) || deleted.contains(path.as_str()))
    }

    fn now_ns(&self) -> i64 {
        #[cfg(test)]
        if let Some(now) = self.now.get() {
            return now;
        }
        clock_ns()
    }

    /// Whether git tracks `path` (an untracked file that is not ignored is not tracked).
    pub(crate) fn is_tracked(&self, path: &str) -> bool {
        self.tracked.contains(path)
    }

    fn read(&self, path: &str) -> Stat {
        // Before the file is looked at: a file changed after this is never trusted as it was.
        let started = self.now_ns();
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
        let stamp = stamp_of(&meta);
        let kept = stamp.and_then(|stamp| self.stats.borrow().trusted(path, &stamp));
        let digest = if let Some(digest) = kept {
            self.trusted.set(self.trusted.get() + 1);
            digest
        } else {
            self.hashed.set(self.hashed.get() + 1);
            let digest = match hash_file(&full) {
                Ok(digest) => digest,
                Err(error) => return Stat::Unreadable(error.to_string()),
            };
            if let Some(stamp) = stamp {
                self.stats.borrow_mut().record(path, stamp, started, digest);
            }
            digest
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

    fn submodules_reached(&self, prefix: &str, wildcard: bool) -> Vec<String> {
        // `app/src/s*` starts in `app/src/`.
        let directory = prefix.rsplit_once('/').map_or("", |(head, _)| head);
        let mut reached: Vec<String> = self
            .submodules
            .iter()
            .filter(|path| {
                let through = prefix == path.as_str()
                    || prefix
                        .strip_prefix(path.as_str())
                        .is_some_and(|rest| rest.starts_with('/'));
                let below = wildcard
                    && (directory.is_empty()
                        || path
                            .strip_prefix(directory)
                            .is_some_and(|rest| rest.starts_with('/')));
                through || below
            })
            .cloned()
            .collect();
        reached.sort();
        reached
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

    const SECOND: i64 = 1_000_000_000;

    /// The stat of a file as the tree reads it.
    fn stamp(dir: &Path, path: &str) -> Stamp {
        let meta = fs::symlink_metadata(dir.join(path)).unwrap();
        stamp_of(&meta).unwrap()
    }

    /// A tree that says it is `later` ns after the file `a/x.txt` was last changed.
    fn tree_at(dir: &Path, stats: StatCache, later: i64) -> DiskTree {
        let tree = DiskTree::open_with(dir, stats).unwrap();
        let stamp = stamp(dir, "a/x.txt");
        tree.now.set(Some(
            stamp.mtime_ns.max(stamp.ctime_ns).saturating_add(later),
        ));
        tree
    }

    #[test]
    fn a_second_tree_reads_no_file_the_first_hashed() {
        let dir = repository("trusted");
        let first = tree_at(&dir, StatCache::new(), 3 * SECOND);
        let digest = first.stat("a/x.txt");
        first.stat("a/y.txt");
        assert_eq!(first.hashed.get(), 2);
        let (stats, listed, counts) = first.into_parts();
        assert_eq!(counts, (0, 2));
        assert_eq!(listed, [".gitignore", "a/x.txt", "a/y.txt"]);
        let second = tree_at(&dir, stats, 4 * SECOND);
        assert_eq!(second.stat("a/x.txt"), digest);
        second.stat("a/y.txt");
        assert_eq!((second.trusted.get(), second.hashed.get()), (2, 0));
        drop(fs::remove_dir_all(dir));
    }

    #[test]
    fn a_changed_file_is_read_whatever_its_size_and_time() {
        let dir = repository("changed");
        let first = tree_at(&dir, StatCache::new(), 3 * SECOND);
        first.stat("a/x.txt");
        let (stats, _, _) = first.into_parts();
        // The same size and the modification time put back: the change time is the system's.
        let old = fs::metadata(dir.join("a/x.txt"))
            .unwrap()
            .modified()
            .unwrap();
        fs::write(dir.join("a/x.txt"), "z\n").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(dir.join("a/x.txt"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let second = tree_at(&dir, stats.clone(), 3 * SECOND);
        assert_eq!(
            second.stat("a/x.txt"),
            Stat::File {
                executable: false,
                digest: Sum::of(b"z\n")
            }
        );
        assert_eq!((second.trusted.get(), second.hashed.get()), (0, 1));
        // A longer file is read as well, and the entry is replaced.
        fs::write(dir.join("a/x.txt"), "a longer text\n").unwrap();
        let (stats, _, _) = second.into_parts();
        let third = tree_at(&dir, stats, 3 * SECOND);
        assert_eq!(
            third.stat("a/x.txt"),
            Stat::File {
                executable: false,
                digest: Sum::of(b"a longer text\n")
            }
        );
        assert_eq!(third.trusted.get(), 0);
        drop(fs::remove_dir_all(dir));
    }

    #[test]
    fn a_file_hashed_within_two_seconds_of_its_last_change_is_read_every_time() {
        let dir = repository("racy");
        let mut stats = StatCache::new();
        for _ in 0..3 {
            let tree = tree_at(&dir, stats, SECOND);
            tree.stat("a/x.txt");
            assert_eq!((tree.trusted.get(), tree.hashed.get()), (0, 1));
            stats = tree.into_parts().0;
        }
        // The two writes of one tick: an entry that holds the digest of the earlier bytes under
        // the stat the later bytes have, recorded a tick after the file changed, is not believed.
        let mut forged = StatCache::new();
        forged.record(
            "a/x.txt",
            stamp(&dir, "a/x.txt"),
            stamp(&dir, "a/x.txt").ctime_ns + 1,
            Sum::of(b"the earlier bytes"),
        );
        let tree = tree_at(&dir, forged, 3 * SECOND);
        assert_eq!(
            tree.stat("a/x.txt"),
            Stat::File {
                executable: false,
                digest: Sum::of(b"x\n")
            }
        );
        // A time in the future is never trusted either.
        let mut future = StatCache::new();
        let mut ahead = stamp(&dir, "a/x.txt");
        ahead.mtime_ns += 3600 * SECOND;
        future.record(
            "a/x.txt",
            ahead,
            ahead.ctime_ns,
            Sum::of(b"the earlier bytes"),
        );
        let tree = tree_at(&dir, future, 3 * SECOND);
        assert_eq!(
            tree.stat("a/x.txt"),
            Stat::File {
                executable: false,
                digest: Sum::of(b"x\n")
            }
        );
        drop(fs::remove_dir_all(dir));
    }

    fn effect(deleted: &[&str], written: &[&str]) -> Effect {
        Effect {
            deleted: deleted.iter().map(|p| (*p).to_owned()).collect(),
            written: written.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    #[test]
    fn the_listing_is_kept_only_when_a_restore_leaves_it_as_git_would_give_it() {
        let dir = repository("listing");
        let tree = DiskTree::open(&dir).unwrap();
        // Listed: .gitignore, a/x.txt, a/y.txt. `ignored.txt` is on the disk, not listed.
        let kept = |deleted: &[&str], written: &[&str]| {
            tree.listed_the_same_after(&effect(deleted, written))
        };
        assert!(kept(&[], &[]), "a hit that wrote and deleted nothing");
        assert!(
            kept(&["a/x.txt"], &["a/x.txt"]),
            "a listed file written again"
        );
        assert!(
            kept(&["ignored.txt"], &["ignored.txt"]),
            "an ignored file written again"
        );
        assert!(kept(&["ignored.txt"], &[]), "an ignored file deleted");
        assert!(!kept(&["a/x.txt"], &[]), "a listed file deleted");
        assert!(
            !kept(&[], &["new.txt"]),
            "a file that was not there and is not listed"
        );
        assert!(
            !kept(&["a/x.txt"], &["new.txt"]),
            "one deleted, another new"
        );
        assert!(!kept(&[], &["a/.gitignore"]), "an ignore file written");
        assert!(
            !kept(&["a/.gitignore"], &["a/.gitignore"]),
            "an ignore file rewritten"
        );
        assert!(
            !kept(&[".gitattributes"], &[]),
            "an attributes file deleted"
        );
        assert!(!kept(&[], &["x/.ignore"]));
        assert!(
            !kept(&[], &[".github/workflows/ci.yml"]),
            "a name that starts with .git"
        );
        drop(fs::remove_dir_all(dir));
    }

    #[test]
    fn a_tree_forgets_what_it_read_and_keeps_its_listing() {
        let dir = repository("forget");
        let tree = DiskTree::open(&dir).unwrap();
        tree.stat("a/x.txt");
        fs::write(dir.join("a/x.txt"), "changed\n").unwrap();
        assert_eq!(tree.reads(), 1);
        tree.forget();
        assert_eq!(
            tree.stat("a/x.txt"),
            Stat::File {
                executable: false,
                digest: Sum::of(b"changed\n")
            }
        );
        assert_eq!(tree.reads(), 2);
        assert_eq!(tree.files(), [".gitignore", "a/x.txt", "a/y.txt"]);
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
