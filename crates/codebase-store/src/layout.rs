//! The names of the store (design/05 section 7).

use std::path::{Path, PathBuf};

/// The file written last into a tree, holding the SHA-256 of the archive it came from. A tree
/// without it is incomplete.
pub const MARKER: &str = ".codebase-installed";

/// The prefix of an extraction, or of a tree set aside, in `tools/<name>/<version>/`.
pub(crate) const TEMP_TREE: &str = ".tmp-";
/// The prefix of a download in `tools/.downloads/`.
pub(crate) const TEMP_DOWNLOAD: &str = "tmp-";

pub(crate) fn tools(home: &Path) -> PathBuf {
    home.join("tools")
}

pub(crate) fn downloads(home: &Path) -> PathBuf {
    tools(home).join(".downloads")
}

pub(crate) fn locks(home: &Path) -> PathBuf {
    tools(home).join(".locks")
}

pub(crate) fn lock_file(home: &Path, name: &str) -> PathBuf {
    locks(home).join(format!("{name}.lock"))
}

pub(crate) fn version_dir(home: &Path, name: &str, version: &str) -> PathBuf {
    tools(home).join(name).join(version)
}
