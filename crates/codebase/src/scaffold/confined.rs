//! Writes below a repository root that never go through a symbolic link (MIS-0046).
//!
//! `codebase new --into-existing`, `codebase add` and `codebase update` write into a directory
//! the owner already has, where `docs/` or a file may be a symbolic link (on Windows, a link or
//! a junction). The decision looks at every component below the root with `symlink_metadata`,
//! which does not follow links: a parent that is a link or not a directory, or a path that is a
//! link, a directory or a special file (a FIFO), is never written. A path with `..`, `.`, an
//! empty segment, a backslash or a `:` (a drive-relative `C:x` or an alternate data stream on
//! Windows) is never written either.
//!
//! The guarantee holds when no other process changes the tree while the command runs. A
//! process that swaps a component for a link between the check and the open is followed, for
//! a new file as well as for one that exists: `create_new` refuses a link only at the last
//! component, and every parent is resolved again when the file is opened (the MIS-0046 review
//! measured 15 writes outside in 200 runs of `new`, 24 in 300 of `update`). Closing that race
//! needs `openat` with `O_NOFOLLOW` on each component, a new dependency.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use codebase_template::write_atomic;

use super::io_error;
use crate::layers::Failure;

/// What a path below the root is, every parent being a real directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry {
    /// Nothing there: the file can be created.
    Absent,
    /// A regular file, not a link.
    File,
    /// A symbolic link (or a junction); `dangling` when what it points to does not exist.
    Link { dangling: bool },
    /// A directory.
    Directory,
    /// A FIFO, a socket or a device.
    Special,
}

/// The reason a path is never written, for the one line that names it.
fn reason(entry: Entry) -> Option<String> {
    match entry {
        Entry::Absent | Entry::File => None,
        Entry::Link { dangling: true } => Some(
            "it is a symbolic link to nothing, kept as it is: a file is never written through a link"
                .to_owned(),
        ),
        Entry::Link { dangling: false } => Some(
            "it is a symbolic link, kept as it is: a file is never written through a link"
                .to_owned(),
        ),
        Entry::Directory => Some("it is a directory".to_owned()),
        Entry::Special => Some("it is not a regular file".to_owned()),
    }
}

/// The reason of an entry that is never written, for a message; empty for one that is.
pub(crate) fn why(entry: Entry) -> String {
    reason(entry).unwrap_or_default()
}

/// The segments of a relative `/` path; `None` when one would leave the root.
fn segments(relative: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = relative.split('/').collect();
    let bad = parts.iter().any(|part| {
        part.is_empty()
            || *part == "."
            || *part == ".."
            || part.contains('\\')
            || part.contains(':')
    });
    if bad || Path::new(relative).is_absolute() {
        None
    } else {
        Some(parts)
    }
}

/// What `relative` (a `/` path) is below `root`. `Err` is the reason it can never be written:
/// a parent is a link or not a directory, or the path leaves the root.
pub(crate) fn inspect(root: &Path, relative: &str) -> Result<Entry, String> {
    let Some(parts) = segments(relative) else {
        return Err("the path is not inside the repository".to_owned());
    };
    let mut current = root.to_path_buf();
    let mut shown = String::new();
    let last = parts.len().saturating_sub(1);
    for (index, segment) in parts.iter().enumerate() {
        current.push(segment);
        if !shown.is_empty() {
            shown.push('/');
        }
        shown.push_str(segment);
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Entry::Absent),
            Err(error) => return Err(format!("`{shown}` cannot be read: {error}")),
        };
        let kind = meta.file_type();
        if index < last {
            if kind.is_symlink() {
                return Err(format!(
                    "`{shown}` is a symbolic link, kept as it is: a file is never written through a link"
                ));
            }
            if !kind.is_dir() {
                return Err(format!("`{shown}` is not a directory"));
            }
            continue;
        }
        return Ok(if kind.is_symlink() {
            Entry::Link {
                dangling: fs::metadata(&current).is_err(),
            }
        } else if kind.is_file() {
            Entry::File
        } else if kind.is_dir() {
            Entry::Directory
        } else {
            Entry::Special
        });
    }
    Ok(Entry::Absent)
}

/// Why `relative` cannot be written or removed below `root`; `None` when it is absent or a
/// regular file below real directories.
pub(crate) fn why_not(root: &Path, relative: &str) -> Option<String> {
    match inspect(root, relative) {
        Ok(entry) => reason(entry),
        Err(reason) => Some(reason),
    }
}

/// The paths of `changes` (a write, or `None` for a removal) that are never written or removed,
/// with the reason of each.
pub(crate) fn blocked<T>(root: &Path, changes: &BTreeMap<String, T>) -> BTreeMap<String, String> {
    changes
        .keys()
        .filter_map(|path| why_not(root, path).map(|reason| (path.clone(), reason)))
        .collect()
}

/// Creates the missing parents of `relative` one by one, never through a link.
fn parents(root: &Path, relative: &str) -> Result<Option<String>, Failure> {
    let Some(parts) = segments(relative) else {
        return Ok(Some("the path is not inside the repository".to_owned()));
    };
    let mut current = root.to_path_buf();
    for segment in parts.iter().take(parts.len().saturating_sub(1)) {
        current.push(segment);
        match fs::create_dir(&current) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(io_error("create", &current, &error)),
        }
        let real = fs::symlink_metadata(&current)
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
        if !real {
            return Ok(Some(format!(
                "`{}` changed while it was written",
                current.display()
            )));
        }
    }
    Ok(None)
}

/// Writes `bytes` to `relative` below `root`, whole (`atomic`, through a renamed temporary
/// file) or in place. `Ok(Some(reason))` is a path that was not written: a link, a special
/// file, a directory, or a parent that is one of those.
pub(crate) fn write(
    root: &Path,
    relative: &str,
    bytes: &[u8],
    atomic: bool,
) -> Result<Option<String>, Failure> {
    let entry = match inspect(root, relative) {
        Ok(entry) => entry,
        Err(reason) => return Ok(Some(reason)),
    };
    if let Some(reason) = reason(entry) {
        return Ok(Some(reason));
    }
    if let Some(reason) = parents(root, relative)? {
        return Ok(Some(reason));
    }
    let path: PathBuf = root.join(relative);
    if atomic {
        // The rename replaces the entry itself: it never writes through a link.
        return write_atomic(&path, bytes)
            .map(|()| None)
            .map_err(|error| io_error("write", &path, &error));
    }
    let opened = if entry == Entry::Absent {
        OpenOptions::new().write(true).create_new(true).open(&path)
    } else {
        OpenOptions::new().write(true).truncate(true).open(&path)
    };
    let mut file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return Ok(Some("it appeared while it was written".to_owned()));
        }
        Err(error) => return Err(io_error("write", &path, &error)),
    };
    file.write_all(bytes)
        .map_err(|error| io_error("write", &path, &error))?;
    Ok(None)
}

/// [`write`] for a file the command cannot do without (the lock, the answers): a path that
/// cannot be written is an error.
pub(crate) fn write_required(
    root: &Path,
    relative: &str,
    bytes: &[u8],
    atomic: bool,
) -> Result<(), Failure> {
    match write(root, relative, bytes, atomic)? {
        None => Ok(()),
        Some(reason) => Err(refusal(relative, &reason)),
    }
}

/// The error of a file the command needs and cannot write.
pub(crate) fn refusal(relative: &str, reason: &str) -> Failure {
    Failure::message(format!(
        "`{relative}` cannot be written: {reason}; nothing was written. Replace the link by a real file or directory, or remove it, and run the command again"
    ))
}

/// Fails when one of `paths` cannot be written, before anything is.
pub(crate) fn require(root: &Path, paths: &[&str]) -> Result<(), Failure> {
    for relative in paths {
        if let Some(reason) = why_not(root, relative) {
            return Err(refusal(relative, &reason));
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::{Entry, inspect, why_not, write};
    use std::fs;
    use std::os::unix::fs::symlink;

    type Test = Result<(), Box<dyn std::error::Error>>;

    fn scratch(name: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let dir =
            std::env::temp_dir().join(format!("codebase-confined-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(dir.join("root"))?;
        fs::create_dir_all(dir.join("outside"))?;
        Ok(dir)
    }

    #[test]
    fn every_kind_of_entry_is_told_apart_without_following_links() -> Test {
        let dir = scratch("kinds")?;
        let root = dir.join("root");
        fs::write(root.join("file"), "x")?;
        fs::create_dir(root.join("dir"))?;
        symlink("../outside", root.join("out"))?;
        symlink("file", root.join("good"))?;
        symlink("../outside/none", root.join("bad"))?;
        assert_eq!(inspect(&root, "none"), Ok(Entry::Absent));
        assert_eq!(inspect(&root, "a/b/c"), Ok(Entry::Absent));
        assert_eq!(inspect(&root, "file"), Ok(Entry::File));
        assert_eq!(inspect(&root, "dir"), Ok(Entry::Directory));
        assert_eq!(inspect(&root, "good"), Ok(Entry::Link { dangling: false }));
        assert_eq!(inspect(&root, "bad"), Ok(Entry::Link { dangling: true }));
        assert!(inspect(&root, "out/x").is_err_and(|why| why.contains("`out`")));
        assert!(inspect(&root, "file/x").is_err_and(|why| why.contains("not a directory")));
        for escape in ["../x", "a/../../x", "/etc/passwd", "a//b", "./a"] {
            assert!(why_not(&root, escape).is_some(), "{escape}");
        }
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// A segment with `:` is a drive-relative path (`C:x`) or an alternate data stream
    /// (`README.md:s`) on Windows: refused on every system, so a layer behaves the same.
    #[test]
    fn a_segment_with_a_colon_is_refused() -> Test {
        let dir = scratch("colon")?;
        let root = dir.join("root");
        for path in ["C:x", "C:/x", "docs/C:x", "README.md:stream", "a/b:c/d"] {
            assert!(why_not(&root, path).is_some(), "{path}");
            assert!(inspect(&root, path).is_err(), "{path}");
            assert!(
                matches!(write(&root, path, b"no", false), Ok(Some(_))),
                "{path}"
            );
        }
        assert!(fs::read_dir(&root)?.next().is_none(), "nothing is written");
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_write_creates_real_parents_and_never_follows_a_link() -> Test {
        let dir = scratch("write")?;
        let root = dir.join("root");
        symlink("../outside", root.join("out"))?;
        assert!(matches!(write(&root, "a/b/c.txt", b"one", false), Ok(None)));
        assert_eq!(fs::read(root.join("a/b/c.txt"))?, b"one");
        assert!(matches!(write(&root, "a/b/c.txt", b"two", false), Ok(None)));
        assert_eq!(fs::read(root.join("a/b/c.txt"))?, b"two");
        assert!(matches!(
            write(&root, "out/x.txt", b"no", false),
            Ok(Some(_))
        ));
        assert!(matches!(write(&root, "out", b"no", true), Ok(Some(_))));
        assert!(fs::read_dir(dir.join("outside"))?.next().is_none());
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
