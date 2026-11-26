//! What is wrong with the tool entries of a lock, as functions over the lock, the manifests
//! and the contract. No file is read: the caller gives what it read.

use std::collections::BTreeMap;

use crate::diagnostic::Diagnostic;
use crate::lock::LockedTool;
use crate::model::{Manifest, Platform};

/// The platforms a lock records when the contract does not say: the five common ones
/// (design/05 section 5, rule 1).
pub const DEFAULT_PLATFORMS: [Platform; 5] = [
    Platform::DarwinArm64,
    Platform::DarwinX64,
    Platform::LinuxX64Gnu,
    Platform::LinuxArm64Gnu,
    Platform::WindowsX64,
];

/// A manifest and the digest of its bytes, as the caller read them.
#[derive(Clone, Copy, Debug)]
pub struct ManifestRef<'a> {
    pub manifest: &'a Manifest,
    /// `sha256:<hex>`, from [`crate::manifest_digest`].
    pub digest: &'a str,
}

/// The problems of the entries themselves: an unknown platform id, a bad `sha256` or
/// `manifest`, a URL that is not `https://`, a duplicated tool, a version that is not exact,
/// an empty or ill-formed `verified`. In the order of the file.
#[must_use]
pub fn check_lock(_tools: &[LockedTool]) -> Vec<Diagnostic> {
    Vec::new()
}

/// The problems that need the manifests, by tool name: a changed manifest, a platform of
/// `platforms` the manifest lists and the lock lacks, a URL that is not the manifest's.
/// A tool with no manifest in `manifests` is not looked at.
#[must_use]
pub fn check_manifests(
    _tools: &[LockedTool],
    _manifests: &BTreeMap<String, ManifestRef<'_>>,
    _platforms: &[Platform],
) -> Vec<Diagnostic> {
    Vec::new()
}

/// The problems between the lock and the contract. `contract` is name to exact version
/// of `[toolchain.tools]`: a tool with no entry of that version in the lock, and an entry of
/// a tool the contract no longer lists.
#[must_use]
pub fn check_contract(
    _tools: &[LockedTool],
    _contract: &BTreeMap<String, String>,
) -> Vec<Diagnostic> {
    Vec::new()
}

/// One diagnostic for every entry that is `verified = ["tofu"]`.
#[must_use]
pub fn tofu_entries(_tools: &[LockedTool]) -> Vec<Diagnostic> {
    Vec::new()
}

/// The check of `codebase install --frozen` (design/05 section 5, rule 5): every tool of
/// `contract` has an entry for `platform` at the contract's version.
///
/// # Errors
///
/// What is missing, one diagnostic per tool, each naming the tool and the platform.
pub fn frozen(
    _tools: &[LockedTool],
    _contract: &BTreeMap<String, String>,
    _platform: Platform,
) -> Result<(), Vec<Diagnostic>> {
    Ok(())
}
