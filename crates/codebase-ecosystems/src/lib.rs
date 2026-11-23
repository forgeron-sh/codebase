//! Manifest readers: npm and Cargo, as pure parsers over bytes. They take a
//! [`FileSource`] and know nothing of the disk or of git.
//!
//! One [`Ecosystem`] trait, two real uses from day one (design/03 section 2). Each reader
//! finds packages, native workspaces and the edges between packages from the manifests
//! alone: no resolver, no network, no `cargo metadata`. [`build_workspace`] runs the
//! readers and applies the contract.

mod cargo;
mod json;
mod npm;
mod semver;

use codebase_model::contract::{Contract, Diagnostic, Location};
use codebase_model::{Discovered, FileSource, Workspace, assemble, codes};

/// A manifest family: finds its packages, workspaces and package-to-package edges.
pub trait Ecosystem {
    /// `npm`, `cargo`: the prefix of aliases and the `ecosystem` of manifests and edges.
    fn name(&self) -> &'static str;

    /// Reads every manifest of this family among `files` (sorted, `/`-separated paths).
    ///
    /// # Errors
    ///
    /// A manifest that cannot be read or parsed, as `CBK-0200` diagnostics.
    fn read(
        &self,
        files: &[String],
        source: &dyn FileSource,
    ) -> Result<Discovered, Vec<Diagnostic>>;
}

/// The readers of this version, in a fixed order.
#[must_use]
pub fn ecosystems() -> [&'static dyn Ecosystem; 2] {
    [&cargo::Cargo, &npm::Npm]
}

/// A `CBK-0200` diagnostic about the manifest `path`.
pub(crate) fn manifest_error(path: &str, message: &str, location: Option<Location>) -> Diagnostic {
    Diagnostic::new(
        codes::MANIFEST,
        format!("cannot read `{path}`: {message}"),
        "the model is built from the manifests of the repository",
        format!("fix the syntax of `{path}`; the location is a line of that file"),
        location,
    )
}

/// Builds the workspace model of a repository from its contract and its files.
///
/// `contract_text` is the text `contract` was parsed from; when given, errors and declared
/// edges carry a line of it.
///
/// # Errors
///
/// A file source that fails, a manifest that cannot be parsed (`CBK-0200`), a path that two
/// kinds match (`CBK-0103`) or a `depends_on` that names no project (`CBK-0201`).
pub fn build_workspace(
    contract: &Contract,
    contract_text: Option<&str>,
    source: &dyn FileSource,
) -> Result<Workspace, Vec<Diagnostic>> {
    let mut files = source.files().map_err(|error| {
        vec![Diagnostic::new(
            codes::SOURCE,
            format!("cannot list the files of the repository: {error}"),
            "the model is built from the files of the repository",
            "check that the directory is a git repository and that `git` works",
            None,
        )]
    })?;
    files.sort();
    files.dedup();
    let mut found = Discovered::default();
    let mut errors = Vec::new();
    for ecosystem in ecosystems() {
        match ecosystem.read(&files, source) {
            Ok(discovered) => found.merge(discovered),
            Err(diagnostics) => errors.extend(diagnostics),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    assemble(contract, contract_text, &found)
}
