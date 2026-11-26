//! The `[[tool]]` entries of `codebase.lock` (design/05 section 5): per tool the exact
//! version, the hash of the manifest used and, per platform, the URL, the sha256 and how the
//! entry was verified. Reading and writing are pure: the text goes in, the text comes out.

use crate::diagnostic::Diagnostic;

/// The name of the lock, as the diagnostics of this module name it.
pub const LOCK_FILE: &str = "codebase.lock";

/// The keys of a `[[tool]]`, the ones the reader accepts.
pub const TOOL_KEYS: [&str; 4] = ["name", "version", "manifest", "platform"];

/// The keys of a `[tool.platform.<id>]`.
pub const PLATFORM_KEYS: [&str; 3] = ["url", "sha256", "verified"];

/// The kinds a `verified` value may start with, besides the lone `tofu`.
pub const VERIFIED_KINDS: [&str; 5] = ["checksums", "attestation", "sigstore", "minisign", "pgp"];

/// A line of the text a value was read from. It says where something is, not what it is, so
/// two lines are always equal: a lock built in code equals the same lock read from text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Line(pub Option<u32>);

impl PartialEq for Line {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Line {}

/// Where the parts of a tool entry are in the text, when it was read from text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolLines {
    /// The `[[tool]]` line.
    pub table: Line,
    pub name: Line,
    pub version: Line,
    pub manifest: Line,
}

/// Where the parts of a platform entry are in the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatformLines {
    /// The `[tool.platform.<id>]` line.
    pub table: Line,
    pub url: Line,
    pub sha256: Line,
    pub verified: Line,
}

/// One tool of the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedTool {
    pub name: String,
    /// The exact version.
    pub version: String,
    /// `sha256:<hex>` of the bytes of the manifest used.
    pub manifest: String,
    pub platforms: Vec<LockedPlatform>,
    pub at: ToolLines,
}

/// One platform of a tool of the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPlatform {
    /// A platform id. It is a string, not a [`crate::Platform`], so that a lock with an id this
    /// version does not know can be read and reported.
    pub id: String,
    pub url: String,
    /// 64 lowercase hex digits, no prefix.
    pub sha256: String,
    /// `tofu`, or `<kind>:<detail>`.
    pub verified: Vec<String>,
    pub at: PlatformLines,
}

impl LockedTool {
    /// A tool built in code, with no place in any text.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        version: impl Into<String>,
        manifest: impl Into<String>,
        platforms: Vec<LockedPlatform>,
    ) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            manifest: manifest.into(),
            platforms,
            at: ToolLines::default(),
        }
    }

    /// The entry of a platform id.
    #[must_use]
    pub fn platform(&self, id: &str) -> Option<&LockedPlatform> {
        self.platforms.iter().find(|platform| platform.id == id)
    }
}

impl LockedPlatform {
    /// A platform entry built in code, with no place in any text.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        url: impl Into<String>,
        sha256: impl Into<String>,
        verified: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            sha256: sha256.into(),
            verified,
            at: PlatformLines::default(),
        }
    }
}

/// The `[[tool]]` entries of the text of a lock, in the order of the file. The other keys of
/// the lock are not looked at here. Only the structure is checked (syntax, unknown keys,
/// missing keys, types); the values are checked by [`crate::check_lock`].
///
/// # Errors
///
/// Every structural problem found, each with its code, key path and line.
pub fn parse_lock(_text: &str) -> Result<Vec<LockedTool>, Vec<Diagnostic>> {
    Ok(Vec::new())
}

/// The text of the entries: the `[[tool]]` blocks in the order of the names, the platforms of
/// each in the order of the platform list, blocks separated by one empty line, every line
/// ending with LF. Nothing for no tool.
#[must_use]
pub fn write_lock(_tools: &[LockedTool]) -> String {
    String::new()
}

/// `sha256:<hex>` of the bytes of a manifest, as the lock records it.
#[must_use]
pub fn manifest_digest(_bytes: &[u8]) -> String {
    String::new()
}
