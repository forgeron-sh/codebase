//! Install a tool into the store, locate its binaries, collect the kept downloads.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

use codebase_fetch::{Limits, Transport, extract, fetch, verify_against_lock};
use codebase_tools::{LockedPlatform, Manifest, Platform, ResolvedArtifact};

use crate::clean;
use crate::error::{StoreError, codes, io_error, shown};
use crate::home::check_home;
use crate::layout::{self, MARKER, TEMP_DOWNLOAD, TEMP_TREE};
use crate::lock;
use crate::tree::{self, unique};

/// A point of an install where a test can stop the process, to see what a crash leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The archive is downloaded into `tools/.downloads/tmp-*`, not yet verified or kept.
    AfterDownload,
    /// The archive is extracted into `tools/<name>/<version>/.tmp-*`.
    AfterExtraction,
    /// The tree is complete, with its marker, still writable, not yet renamed to its final name.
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

/// Installs the tool of `manifest` at `version` for `platform`, from the lock `entry` of that
/// platform, into `tools/<name>/<version>/<platform>/` under `home`, and says where its binaries
/// are.
///
/// A tree that is complete (its marker holds the SHA-256 of `entry`) is returned as it is, with
/// no network access. Otherwise the archive is downloaded to `tools/.downloads/tmp-*`, verified
/// against `entry` and kept as `tools/.downloads/<sha256>`, extracted into
/// `tools/<name>/<version>/.tmp-*`, checked, marked, renamed to its final name and made
/// read-only. A failure leaves nothing under a final name.
///
/// # Errors
///
/// A name, version, platform or entry that cannot name a place in the store
/// ([`codes::INVALID_INPUT`], or the code of `codebase-tools` for a version), a download,
/// verification or extraction that fails (the code of `codebase-fetch`), an archive that holds
/// the marker ([`codes::RESERVED_NAME`]), a file of the store that cannot be written
/// ([`codes::IO`]).
pub fn install(
    home: &Path,
    entry: &LockedPlatform,
    manifest: &Manifest,
    version: &str,
    platform: Platform,
    transport: &dyn Transport,
    options: &Options,
) -> Result<Installed, StoreError> {
    check_home(home)?;
    let name = manifest.name.as_str();
    check_name(name)?;
    let artifact = artifact_of(home, manifest, version, platform)?;
    let bin = bin_components(name, &artifact.bin_path)?;
    check_entry(name, entry, platform)?;
    let version_dir = layout::version_dir(home, name, version);
    let target = version_dir.join(platform.id());

    // Shared with every other install, exclusive to `gc_downloads`: the kept archive stays
    // until this install has extracted it.
    let _downloads = lock::downloads_shared(home, options.lock_wait)?;
    let _lock = lock::tool(home, name, options.lock_wait)?;
    // What a crashed install of this tool left is removed once it is stale. Under the lock none
    // of it can be live, but the age is the one rule for every temporary name of the store.
    clean::own(home, name, options.stale_after);
    if tree::is_complete(&target, &entry.sha256) && tree::is_file_inside(&target, &bin) {
        return Ok(Installed {
            bins: bins_of(home, &target, &artifact, &bin)?,
            dir: target,
            outcome: Outcome::AlreadyInstalled,
        });
    }
    let (archive, outcome) = obtain(home, name, entry, transport, options)?;
    let staging = place(
        home,
        &version_dir,
        &archive,
        (&artifact, &bin),
        name,
        entry,
        options,
    )?;
    replace(home, &version_dir, &staging, &target)?;
    Ok(Installed {
        bins: bins_of(home, &target, &artifact, &bin)?,
        dir: target,
        outcome,
    })
}

/// The absolute path of each binary of an installed tool: the `bin_path` of the platform's
/// artifact, in `tools/<name>/<version>/<platform>/`. Reads only.
///
/// # Errors
///
/// The tool is not installed, or its tree is not complete ([`codes::NOT_INSTALLED`]); the
/// name cannot name a place in the store or is not the manifest's ([`codes::INVALID_INPUT`]).
pub fn locate(
    home: &Path,
    name: &str,
    version: &str,
    platform: Platform,
    manifest: &Manifest,
) -> Result<Vec<BinPath>, StoreError> {
    check_home(home)?;
    check_name(name)?;
    if manifest.name != name {
        return Err(StoreError::new(
            codes::INVALID_INPUT,
            format!(
                "`{name}` is not the tool of the manifest given, `{}`",
                manifest.name
            ),
            "the binaries of a tool are found with its own manifest",
            "pass the manifest of the tool",
            name,
            "name",
        ));
    }
    let artifact = artifact_of(home, manifest, version, platform)?;
    let bin = bin_components(name, &artifact.bin_path)?;
    let target = layout::version_dir(home, name, version).join(platform.id());
    if tree::marker_of(&target).is_none() || !tree::is_file_inside(&target, &bin) {
        return Err(not_installed(home, &target, name, version, platform));
    }
    bins_of(home, &target, &artifact, &bin)
}

/// The SHA-256 of the archive the tree of `name` at `version` for `platform` was extracted
/// from, as its marker holds it, or `None` when there is no tree with a marker. It only reads:
/// whether the binary is there is [`locate`]'s.
///
/// # Errors
///
/// A home that is not absolute ([`codes::HOME`]), a name or a version that cannot name a place
/// in the store ([`codes::INVALID_INPUT`]).
pub fn installed_archive(
    home: &Path,
    name: &str,
    version: &str,
    platform: Platform,
) -> Result<Option<String>, StoreError> {
    check_home(home)?;
    check_name(name)?;
    if !crate::is_plain_version(version) {
        return Err(StoreError::new(
            codes::INVALID_INPUT,
            format!("{version:?} is not an exact version"),
            "a version is a folder of the store",
            "pass the exact version of the contract",
            name,
            "version",
        ));
    }
    let target = layout::version_dir(home, name, version).join(platform.id());
    Ok(tree::marker_of(&target))
}

/// Removes the archives of `tools/.downloads` whose SHA-256 is not in `keep`, and returns them.
/// A temporary name (`tmp-*`, a download being written) and any name that is not a SHA-256 are
/// never removed.
///
/// # Errors
///
/// An install runs: nothing is removed ([`codes::LOCK_TIMEOUT`]); a download cannot be listed
/// or removed ([`codes::IO`]).
pub fn gc_downloads(home: &Path, keep: &[Sha256]) -> Result<Vec<Sha256>, StoreError> {
    check_home(home)?;
    // No install runs while this is held, and none starts: none can be between the check of a
    // kept archive and its extraction.
    let _downloads = lock::downloads_exclusive(home)?;
    let dir = layout::downloads(home);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(home, "list", &dir, &error)),
    };
    let mut removed = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_error(home, "list", &dir, &e))?;
        let Some(sha256) = entry.file_name().to_str().and_then(Sha256::parse) else {
            continue;
        };
        if keep.contains(&sha256) {
            continue;
        }
        let path = entry.path();
        tree::remove_tree(&path).map_err(|e| io_error(home, "remove", &path, &e))?;
        removed.push(sha256);
    }
    removed.sort();
    Ok(removed)
}

fn hook(options: &Options, stage: Stage) {
    if let Some(hook) = options.test_hook {
        hook(stage);
    }
}

/// The archive of `entry`: the kept download when it is there and still matches the lock,
/// else a new download, unless offline.
fn obtain(
    home: &Path,
    name: &str,
    entry: &LockedPlatform,
    transport: &dyn Transport,
    options: &Options,
) -> Result<(PathBuf, Outcome), StoreError> {
    let kept = layout::downloads(home).join(&entry.sha256);
    if fs::symlink_metadata(&kept).is_ok_and(|meta| meta.is_file()) {
        // Checked every time: the file may have changed on disk since it was verified.
        match verify_against_lock(&kept, name, entry) {
            Ok(()) => return Ok((kept, Outcome::FromDownloads)),
            Err(error) if options.offline => return Err(StoreError::from_fetch(&error, home)),
            // Online, a file that does not match was removed and is downloaded again.
            Err(_) => {}
        }
    }
    if options.offline {
        return Err(offline_missing(home, &kept, name, entry));
    }
    let archive = download(home, name, entry, transport, options)?;
    Ok((archive, Outcome::Downloaded))
}

/// Downloads the archive of `entry` into a temporary directory of `tools/.downloads`, verifies
/// it against the lock and keeps it as `tools/.downloads/<sha256>`.
fn download(
    home: &Path,
    name: &str,
    entry: &LockedPlatform,
    transport: &dyn Transport,
    options: &Options,
) -> Result<PathBuf, StoreError> {
    let downloads = layout::downloads(home);
    fs::create_dir_all(&downloads).map_err(|e| io_error(home, "create", &downloads, &e))?;
    let scratch = downloads.join(unique(TEMP_DOWNLOAD));
    let fetch_options = codebase_fetch::Options {
        limits: options.limits.clone(),
        offline: options.offline,
    };
    let kept = downloads.join(&entry.sha256);
    let outcome = fetch(&entry.url, &scratch, &fetch_options, transport)
        .map_err(|e| {
            // `CODEBASE_OFFLINE=1`, read by `codebase-fetch`, says the same as `offline`.
            if e.code() == codebase_fetch::codes::OFFLINE {
                offline_missing(home, &kept, name, entry)
            } else {
                StoreError::from_fetch(&e, home)
            }
        })
        .and_then(|got| {
            hook(options, Stage::AfterDownload);
            verify_against_lock(&got.path, name, entry)
                .map_err(|e| StoreError::from_fetch(&e, home))?;
            // Flushing a file to disk needs a handle that may write it: on Windows,
            // `FlushFileBuffers` on a handle opened for reading is refused.
            OpenOptions::new()
                .write(true)
                .open(&got.path)
                .and_then(|file| file.sync_all())
                .map_err(|e| io_error(home, "write", &got.path, &e))?;
            fs::rename(&got.path, &kept).map_err(|e| io_error(home, "rename", &got.path, &e))
        });
    // The scratch directory is empty once the archive is kept, and is a temporary name anyway.
    drop(tree::remove_tree(&scratch));
    outcome.map(|()| kept)
}

/// Extracts `archive` into a new temporary directory of `version_dir`, checks it, writes the
/// marker and makes it read-only. Returns the directory, ready to be renamed.
fn place(
    home: &Path,
    version_dir: &Path,
    archive: &Path,
    artifact: (&ResolvedArtifact, &[String]),
    name: &str,
    entry: &LockedPlatform,
    options: &Options,
) -> Result<PathBuf, StoreError> {
    fs::create_dir_all(version_dir).map_err(|e| io_error(home, "create", version_dir, &e))?;
    let staging = version_dir.join(unique(TEMP_TREE));
    let outcome = fill(home, &staging, archive, artifact, name, entry, options);
    if outcome.is_err() {
        // What is left has a temporary name either way; removing it now saves the next run.
        drop(tree::remove_tree(&staging));
    }
    outcome.map(|()| staging)
}

fn fill(
    home: &Path,
    staging: &Path,
    archive: &Path,
    (artifact, bin): (&ResolvedArtifact, &[String]),
    name: &str,
    entry: &LockedPlatform,
    options: &Options,
) -> Result<(), StoreError> {
    extract(
        archive,
        artifact.archive,
        &artifact.bin_path,
        staging,
        &options.limits,
    )
    .map_err(|e| StoreError::from_fetch(&e, home))?;
    hook(options, Stage::AfterExtraction);
    if fs::symlink_metadata(staging.join(MARKER)).is_ok() {
        return Err(reserved(home, archive, name, &entry.id));
    }
    // `extract` checked the binary; the tree is checked again, as `locate` will, as it is marked.
    if !tree::is_file_inside(staging, bin) {
        return Err(bin_missing(name, &artifact.bin_path, &entry.id));
    }
    tree::write_marker(staging, &entry.sha256)
        .map_err(|e| io_error(home, "write", &staging.join(MARKER), &e))?;
    hook(options, Stage::BeforeRename);
    Ok(())
}

/// Renames the complete `staging` to `target`. A tree already there is incomplete or from
/// another archive: it is first renamed to a temporary name, then removed. The tree is made
/// read-only after its rename.
fn replace(
    home: &Path,
    version_dir: &Path,
    staging: &Path,
    target: &Path,
) -> Result<(), StoreError> {
    if fs::symlink_metadata(target).is_ok() {
        let aside = version_dir.join(unique(TEMP_TREE));
        // An installed tree is read-only, and macOS renames a directory only when it may write
        // it (its `..` entry changes).
        let renamed = tree::make_top_writable(target).and_then(|()| fs::rename(target, &aside));
        if let Err(error) = renamed {
            drop(tree::remove_tree(staging));
            return Err(io_error(home, "rename", target, &error));
        }
        // A tree set aside that cannot be removed now has a temporary name: it is removed
        // later, as stale.
        drop(tree::remove_tree(&aside));
    }
    fs::rename(staging, target).map_err(|error| {
        drop(tree::remove_tree(staging));
        io_error(home, "rename", staging, &error)
    })?;
    // Read-only only once renamed, for the same reason. A crash here leaves a complete tree
    // that is still writable: complete does not depend on the mode.
    tree::make_read_only(target).map_err(|e| io_error(home, "make read-only", target, &e))
}

fn artifact_of(
    home: &Path,
    manifest: &Manifest,
    version: &str,
    platform: Platform,
) -> Result<ResolvedArtifact, StoreError> {
    manifest
        .artifact(platform, version)
        .map_err(|diagnostic| StoreError::from_tools(&diagnostic, home))?
        .ok_or_else(|| {
            StoreError::new(
                codebase_fetch::codes::NO_ARTIFACT,
                format!(
                    "the manifest of `{}` has no artifact for `{}`",
                    manifest.name,
                    platform.id()
                ),
                "a tool is installed from the artifact its manifest lists for the platform",
                "add the platform to an `[[artifact]]` of the manifest",
                manifest.name.as_str(),
                "artifact",
            )
        })
}

fn bins_of(
    home: &Path,
    target: &Path,
    artifact: &ResolvedArtifact,
    components: &[String],
) -> Result<Vec<BinPath>, StoreError> {
    let mut bin = target.to_path_buf();
    bin.extend(components);
    let path = std::path::absolute(&bin).map_err(|e| io_error(home, "resolve", &bin, &e))?;
    Ok(vec![BinPath {
        bin_path: artifact.bin_path.clone(),
        path,
    }])
}

/// A tool name is a folder of the store: letters, digits, `.`, `_` and `-`, not starting with
/// `.` (the rule of `codebase_tools::parse`, checked again for a manifest built in code).
pub(crate) fn check_name(name: &str) -> Result<(), StoreError> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !reserved_on_windows(name)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        return Ok(());
    }
    Err(StoreError::new(
        codes::INVALID_INPUT,
        format!("{name:?} is not a plain tool name"),
        "the name of a tool is a folder of the store on every system: letters, digits, `.`, `_` and `-`, not starting or ending with `.`, and not a name Windows reserves (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`, with any extension)",
        "fix `name` in the manifest; `codebase_tools::parse` says what to change",
        name,
        "name",
    ))
}

/// `con`, `prn`, `aux`, `nul`, `com1`..`com9`, `lpt1`..`lpt9`, in any case, with or without an
/// extension: Windows opens a device for them in any folder. Refused everywhere, so that a store
/// made on one system holds the same names as on another.
fn reserved_on_windows(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    numbered
        .is_some_and(|digit| matches!(digit, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"))
}

/// The components of `bin_path`: relative, `/`-separated, none empty, `.` or `..`, no
/// backslash, colon (a drive) or NUL. The rule `extract` applies, checked here too because
/// `locate` and a complete tree join it to a directory without extracting anything.
fn bin_components(name: &str, bin_path: &str) -> Result<Vec<String>, StoreError> {
    let components: Vec<String> = bin_path.split('/').map(str::to_owned).collect();
    let ok = !bin_path.is_empty()
        && components.iter().all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':', '\0'])
        });
    if ok {
        return Ok(components);
    }
    Err(StoreError::new(
        codes::INVALID_INPUT,
        format!("the `bin_path` of `{name}`, {bin_path:?}, is not a path inside its tree"),
        "the binary is found at `bin_path` inside the tree of the tool: relative, `/`-separated, without an empty, `.` or `..` component, a backslash, a drive or a NUL",
        "fix `bin_path` in the manifest; `codebase_tools::parse` says what to change",
        name,
        "bin_path",
    ))
}

fn check_entry(name: &str, entry: &LockedPlatform, platform: Platform) -> Result<(), StoreError> {
    if entry.id != platform.id() {
        return Err(StoreError::new(
            codes::INVALID_INPUT,
            format!(
                "the lock entry given for `{name}` is the one of `{}`, not of `{}`",
                entry.id,
                platform.id()
            ),
            "a tool is installed from the lock entry of the platform it is installed for",
            "pass the entry `[tool.platform.<platform>]` of the platform",
            name,
            format!("tool.platform.{}", entry.id),
        ));
    }
    if Sha256::parse(&entry.sha256).is_none() {
        return Err(StoreError::new(
            codes::INVALID_INPUT,
            format!(
                "the lock entry of `{name}` for `{}` has the sha256 {:?}, not 64 lowercase hex digits",
                entry.id, entry.sha256
            ),
            "the SHA-256 of the lock names the kept download and checks it",
            "run `codebase check`, which says what is wrong with the lock, and lock the tool again",
            name,
            format!("tool.platform.{}.sha256", entry.id),
        ));
    }
    Ok(())
}

fn not_installed(
    home: &Path,
    target: &Path,
    name: &str,
    version: &str,
    platform: Platform,
) -> StoreError {
    StoreError::new(
        codes::NOT_INSTALLED,
        format!(
            "`{name}` {version} is not installed for `{}`",
            platform.id()
        ),
        "a tool is found in the store only once its tree is complete, with its marker",
        "run `codebase install`, which installs the tools of the lock",
        shown(home, target),
        name,
    )
}

fn offline_missing(home: &Path, kept: &Path, name: &str, entry: &LockedPlatform) -> StoreError {
    StoreError::new(
        codes::OFFLINE_MISSING,
        format!(
            "`{name}` for `{}` is not installed, and its archive (SHA-256 {}) is not among the kept downloads",
            entry.id, entry.sha256
        ),
        "offline (`--offline` or `CODEBASE_OFFLINE=1`), a tool is installed from `tools/.downloads` only",
        "run `codebase install` once with the network on: the archive is kept for the next offline install",
        shown(home, kept),
        name,
    )
}

fn reserved(home: &Path, archive: &Path, name: &str, platform: &str) -> StoreError {
    StoreError::new(
        codes::RESERVED_NAME,
        format!("the archive of `{name}` for `{platform}` holds `{MARKER}` at its root"),
        "that name marks a complete install in the store: an archive that brings its own could make a broken tree look complete",
        "this archive cannot be installed into the store; use another artifact of the tool or report it to its vendor",
        shown(home, archive),
        MARKER,
    )
}

fn bin_missing(name: &str, bin_path: &str, platform: &str) -> StoreError {
    StoreError::new(
        codebase_fetch::codes::BIN_MISSING,
        format!("`{bin_path}` is not a regular file in the tree of `{name}` for `{platform}`"),
        "an installed tree holds the binary its manifest names",
        "fix `bin_path` in the manifest",
        name,
        "bin_path",
    )
}
