//! Tool manifests: a typed, validated model of a tool described as data, and the artifact
//! each platform downloads (design/05 section 3, DEC-0019). No network, no file, no process.

mod artifact;
mod diagnostic;
mod licence;
mod lock;
mod lock_check;
mod model;
mod native;
mod parse;
mod template;

pub use diagnostic::{Diagnostic, codes};
pub use lock::{
    LOCK_FILE, Line, LockedPlatform, LockedTool, PLATFORM_KEYS, PlatformLines, TOOL_KEYS,
    ToolLines, VERIFIED_KINDS, manifest_digest, parse_lock, write_lock,
};
pub use lock_check::{
    DEFAULT_PLATFORMS, ManifestRef, check_contract, check_lock, check_manifests, frozen,
    is_exact_version, tofu_entries,
};
pub use model::{
    Archive, Artifact, ChecksumFormat, Checksums, Manifest, Platform, Provenance, ResolvedArtifact,
    Verify, Versions,
};
pub use native::{NativePin, native_file, native_pin};

/// Parses and checks a tool manifest. `path` is how the caller names the manifest in
/// messages.
///
/// # Errors
///
/// Every problem found, in source order, each with a code, what, why, fix, the manifest,
/// the key path and, when it has a place in the text, the line.
pub fn parse(path: &str, source: &str) -> Result<Manifest, Vec<Diagnostic>> {
    parse::analyse(path, source)
}

/// The JSON Schema (2020-12) of the manifest, generated from the Rust types, with a final
/// newline. It is committed at `schema/codebase-tool-manifest-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Manifest);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
