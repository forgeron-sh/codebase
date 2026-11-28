//! Whole-or-absent writes of `codebase.lock` and `codebase.toml` (MIS-0024).

use std::io;
use std::path::{Path, PathBuf};

/// A write prepared under a temporary name next to its target, not yet renamed onto it.
#[derive(Debug)]
pub struct Staged {
    temporary: PathBuf,
    target: PathBuf,
}

impl Staged {
    /// The temporary file.
    #[must_use]
    pub fn temporary(&self) -> &Path {
        &self.temporary
    }

    /// The file the write replaces.
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Renames the temporary file onto the target.
    ///
    /// # Errors
    ///
    /// The rename failed.
    pub fn commit(self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Writes `bytes` under a temporary name next to `path` and puts it on disk.
///
/// # Errors
///
/// The file could not be created, written or synced.
pub fn stage(path: &Path, bytes: &[u8]) -> io::Result<Staged> {
    let _ = (path, bytes);
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Writes `bytes` to `path` whole, or leaves `path` as it was.
///
/// # Errors
///
/// The temporary file could not be written, or the rename failed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    stage(path, bytes)?.commit()
}
