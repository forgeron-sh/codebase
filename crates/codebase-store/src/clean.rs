//! Removing what a process that is gone left behind: temporary names older than the stale
//! limit, never those of an install that is running.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::{StoreError, io_error, shown};
use crate::install::{Options, check_name};
use crate::layout::{self, TEMP_DOWNLOAD, TEMP_TREE};
use crate::lock::ToolLock;
use crate::tree;

/// Removes the temporary names of the store older than `options.stale_after`:
/// `tools/.downloads/tmp-*` and `tools/<name>/<version>/.tmp-*`. The trees of a tool whose lock
/// another process holds are not looked at, and a younger name is kept, so a live install is
/// never touched. Returns what was removed, relative to the home, `/`-separated and sorted.
///
/// # Errors
///
/// A directory of the store cannot be listed, or a stale name removed ([`crate::codes::IO`]).
pub fn clean_temporary(home: &Path, options: &Options) -> Result<Vec<String>, StoreError> {
    let stale = options.stale_after;
    let mut removed = Vec::new();
    for tool in subdirectories(home, &layout::tools(home))? {
        let Some(name) = tool.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if check_name(name).is_err() {
            continue;
        }
        let Some(_lock) = ToolLock::try_acquire(home, name)? else {
            continue;
        };
        for version in subdirectories(home, &tool)? {
            removed.extend(remove_stale(home, &version, TEMP_TREE, stale)?);
        }
    }
    removed.extend(remove_stale(
        home,
        &layout::downloads(home),
        TEMP_DOWNLOAD,
        stale,
    )?);
    let mut shown_names: Vec<String> = removed.iter().map(|path| shown(home, path)).collect();
    shown_names.sort();
    Ok(shown_names)
}

/// What `install` cleans under the lock of its tool: the tool's own stale trees and the stale
/// downloads. A failure is not the install's: what cannot be removed now is removed later.
pub(crate) fn own(home: &Path, name: &str, stale: Duration) {
    let versions = subdirectories(home, &layout::tools(home).join(name)).unwrap_or_default();
    for version in versions {
        drop(remove_stale(home, &version, TEMP_TREE, stale));
    }
    drop(remove_stale(
        home,
        &layout::downloads(home),
        TEMP_DOWNLOAD,
        stale,
    ));
}

/// The directories in `dir` whose name does not start with `.` (the store's own), none when
/// `dir` does not exist.
fn subdirectories(home: &Path, dir: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(home, "list", dir, &error)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_error(home, "list", dir, &e))?;
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        if is_dir && !hidden {
            out.push(entry.path());
        }
    }
    Ok(out)
}

/// Removes the names of `dir` that start with `prefix` and were last changed `stale` ago or more.
fn remove_stale(
    home: &Path,
    dir: &Path,
    prefix: &str,
    stale: Duration,
) -> Result<Vec<PathBuf>, StoreError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(home, "list", dir, &error)),
    };
    let now = SystemTime::now();
    let mut removed = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_error(home, "list", dir, &e))?;
        if !entry.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        let path = entry.path();
        // A time in the future, or none, is not stale: the name is kept.
        let age = fs::symlink_metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok());
        if age.is_none_or(|age| age < stale) {
            continue;
        }
        tree::remove_tree(&path).map_err(|e| io_error(home, "remove", &path, &e))?;
        removed.push(path);
    }
    Ok(removed)
}
