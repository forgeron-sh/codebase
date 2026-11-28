//! Install, locate and clean (placeholder bodies: the tests of milestone J1 come first).

use std::path::{Path, PathBuf};
use std::time::Duration;

use codebase_fetch::{Limits, Transport};
use codebase_tools::{LockedPlatform, Manifest, Platform};

use crate::error::{StoreError, codes};

/// A point of an install where a test can stop the process, to see what a crash leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The archive is downloaded into `tools/.downloads/tmp-*`, not yet verified or kept.
    AfterDownload,
    /// The archive is extracted into `tools/<name>/<version>/.tmp-*`.
    AfterExtraction,
    /// The tree is complete and read-only, not yet renamed to its final name.
    BeforeRename,
}

/// What [`install`] is given besides its arguments.
#[derive(Clone, Debug)]
pub struct Options {
    /// No network: install from `tools/.downloads` only.
    pub offline: bool,
    /// The limits of a download and of an extraction (`codebase-fetch`).
    pub limits: Limits,
    /// A temporary name older than this is left by a process that is gone, and is removed.
    /// Default 1 hour.
    pub stale_after: Duration,
    /// How long to wait for another install of the same tool. Default 10 minutes.
    pub lock_wait: Duration,
    /// Called at each [`Stage`]. For tests only: `None` in every production path.
    #[doc(hidden)]
    pub test_hook: Option<fn(Stage)>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            offline: false,
            limits: Limits::default(),
            stale_after: Duration::from_secs(60 * 60),
            lock_wait: Duration::from_secs(10 * 60),
            test_hook: None,
        }
    }
}

/// How an install got its tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The tree was complete already: nothing was read from the network or the downloads.
    AlreadyInstalled,
    /// Extracted from the archive kept in `tools/.downloads`.
    FromDownloads,
    /// Downloaded, verified, kept and extracted.
    Downloaded,
}

/// A binary of an installed tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinPath {
    /// Where it is in the tree, as the manifest's `bin_path` says for the platform.
    pub bin_path: String,
    /// Its absolute path.
    pub path: PathBuf,
}

/// An installed tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// `tools/<name>/<version>/<platform>` under the home.
    pub dir: PathBuf,
    pub bins: Vec<BinPath>,
    pub outcome: Outcome,
}

/// The SHA-256 of a kept download: 64 lowercase hex digits.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256(String);

impl Sha256 {
    /// `None` when `text` is not 64 lowercase hex digits.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let ok = text.len() == 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        ok.then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn not_yet() -> StoreError {
    StoreError::new(codes::IO, "not written yet", "", "", "", "")
}

/// Installs `manifest`'s tool at `version` for `platform` from the lock `entry`.
///
/// # Errors
///
/// See `docs/store.md`.
pub fn install(
    home: &Path,
    entry: &LockedPlatform,
    manifest: &Manifest,
    version: &str,
    platform: Platform,
    transport: &dyn Transport,
    options: &Options,
) -> Result<Installed, StoreError> {
    let _ = (home, entry, manifest, version, platform, transport, options);
    Err(not_yet())
}

/// The binaries of an installed tool.
///
/// # Errors
///
/// The tool is not installed.
pub fn locate(
    home: &Path,
    name: &str,
    version: &str,
    platform: Platform,
    manifest: &Manifest,
) -> Result<Vec<BinPath>, StoreError> {
    let _ = (home, name, version, platform, manifest);
    Err(not_yet())
}

/// Removes the stale temporary names of the store.
///
/// # Errors
///
/// A name cannot be removed.
pub fn clean_temporary(home: &Path, options: &Options) -> Result<Vec<String>, StoreError> {
    let _ = (home, options);
    Err(not_yet())
}

/// Removes the kept downloads not in `keep`.
///
/// # Errors
///
/// A download cannot be removed.
pub fn gc_downloads(home: &Path, keep: &[Sha256]) -> Result<Vec<Sha256>, StoreError> {
    let _ = (home, keep);
    Err(not_yet())
}
