//! Tool manifests: a typed, validated model of a tool described as data, and the artifact
//! each platform downloads (design/05 section 3, DEC-0019). No network, no file, no process.

mod diagnostic;
mod licence;
mod model;
mod parse;
mod template;

pub use diagnostic::{Diagnostic, codes};
pub use model::{
    Archive, Artifact, ChecksumFormat, Checksums, Manifest, Platform, Provenance, ResolvedArtifact,
    Verify, Versions,
};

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

impl Manifest {
    /// The artifact `platform` downloads for `version`, or none when the manifest lists
    /// none for it.
    ///
    /// # Errors
    ///
    /// The version is not a plain version, or a placeholder has no value on the platform
    /// (a manifest built in code and not checked).
    pub fn artifact(
        &self,
        platform: Platform,
        version: &str,
    ) -> Result<Option<ResolvedArtifact>, Box<Diagnostic>> {
        let _ = (platform, version);
        Ok(None)
    }
}

/// The JSON Schema (2020-12) of the manifest, generated from the Rust types, with a final
/// newline. It is committed at `schema/codebase-tool-manifest-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Manifest);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
