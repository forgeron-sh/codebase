//! File system steps of the store: unique temporary names, read-only trees and their removal,
//! the marker of a complete tree.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::layout::MARKER;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A name that no other install, in this process or another, picks at the same time: the
/// process id, the time and a counter.
pub(crate) fn unique(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    format!(
        "{prefix}{:x}-{nanos:x}-{:x}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// A tree is complete when it is a directory, not a link, whose marker is a regular file that
/// holds `sha256`.
pub(crate) fn is_complete(tree: &Path, sha256: &str) -> bool {
    marker_of(tree).is_some_and(|found| found == sha256)
}

/// The hash a complete-looking tree holds in its marker, or `None` when it is not one.
pub(crate) fn marker_of(tree: &Path) -> Option<String> {
    let is_dir = fs::symlink_metadata(tree).is_ok_and(|meta| meta.is_dir());
    let marker = tree.join(MARKER);
    let is_file = fs::symlink_metadata(&marker).is_ok_and(|meta| meta.is_file());
    if !(is_dir && is_file) {
        return None;
    }
    fs::read_to_string(marker)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// True when `components`, followed from `root` without following any link, name a regular
/// file: each component before the last is a directory, and none is a link.
pub(crate) fn is_file_inside(root: &Path, components: &[String]) -> bool {
    let mut at = root.to_path_buf();
    let count = components.len();
    for (index, part) in components.iter().enumerate() {
        at.push(part);
        let Ok(meta) = fs::symlink_metadata(&at) else {
            return false;
        };
        let last = index + 1 == count;
        let fits = if last { meta.is_file() } else { meta.is_dir() };
        if !fits {
            return false;
        }
    }
    count > 0
}

/// Writes the marker, last, and puts it on disk before the tree is renamed.
pub(crate) fn write_marker(tree: &Path, sha256: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tree.join(MARKER))?;
    file.write_all(format!("{sha256}\n").as_bytes())?;
    file.sync_all()
}

/// Takes the write permission away from every file and directory of the tree; links are left
/// as they are (their own mode is not used, and changing it would follow them).
pub(crate) fn make_read_only(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            make_read_only(&entry?.path())?;
        }
        // Outside Unix the read-only attribute of a directory says nothing about its entries,
        // and it is not set.
        if cfg!(not(unix)) {
            return Ok(());
        }
    }
    let mut permissions = meta.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions)
}

/// Gives the write permission back to the owner, then removes the tree. An absent path is not
/// an error.
pub(crate) fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(meta) if !meta.is_dir() => return fs::remove_file(path),
        Ok(_) => {}
    }
    make_writable(path)?;
    fs::remove_dir_all(path)
}

/// Gives the write permission back to the owner of `path` alone, not to its entries.
pub(crate) fn make_top_writable(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let wanted = writable(meta.permissions());
    if wanted != meta.permissions() {
        fs::set_permissions(path, wanted)?;
    }
    Ok(())
}

fn make_writable(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let wanted = writable(meta.permissions());
    if wanted != meta.permissions() {
        fs::set_permissions(path, wanted)?;
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            make_writable(&entry?.path())?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn writable(permissions: fs::Permissions) -> fs::Permissions {
    use std::os::unix::fs::PermissionsExt;
    fs::Permissions::from_mode(permissions.mode() | 0o200)
}

#[cfg(not(unix))]
fn writable(mut permissions: fs::Permissions) -> fs::Permissions {
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "outside Unix this only clears the read-only attribute"
    )]
    permissions.set_readonly(false);
    permissions
}
