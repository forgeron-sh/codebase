//! Check a download against the lock, and make a lock entry from a download.

use std::path::Path;

use codebase_tools::{LockedPlatform, Manifest, Platform};

use crate::error::{FetchError, codes};
use crate::limits::Options;
use crate::transport::Transport;

/// A lock entry for one platform, made from a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntry {
    /// The platform id, the URL, the SHA-256 and how it was verified.
    pub entry: LockedPlatform,
    /// The kinds of `[verify].provenance` the manifest declares: nothing here checked them.
    pub unverified_provenance: Vec<String>,
}

/// Checks the SHA-256 of `file` against `entry`, whatever `entry.verified` says. A file that
/// does not match is removed.
///
/// # Errors
///
/// The hashes differ, or the file cannot be read.
pub fn verify_against_lock(
    file: &Path,
    _tool: &str,
    _entry: &LockedPlatform,
) -> Result<(), FetchError> {
    Err(FetchError::new(
        codes::IO,
        "not implemented yet",
        "",
        "",
        file.display().to_string(),
        "",
    ))
}

/// Downloads the artifact of `platform`, hashes it and, when the manifest has a checksum file,
/// checks it against that file.
///
/// # Errors
///
/// The manifest has no artifact for the platform, a download fails, the checksum file is
/// unreadable or does not match.
pub fn create_entry(
    manifest: &Manifest,
    _version: &str,
    platform: Platform,
    _transport: &dyn Transport,
    _dir: &Path,
    _options: &Options,
) -> Result<NewEntry, FetchError> {
    Err(FetchError::new(
        codes::IO,
        "not implemented yet",
        "",
        "",
        manifest.name.as_str(),
        platform.id(),
    ))
}
