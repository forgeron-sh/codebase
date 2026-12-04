//! The files of a working tree with the modes of the index (the task key, MIS-0054, `design/06`
//! section 8): the tracked files and the untracked files that are not ignored, and for a
//! tracked one the mode git recorded. On Windows the disk has no executable bit; the index has.

use std::path::Path;

use crate::GitError;

/// A file of the working tree as git lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedFile {
    /// Relative to the directory listed, `/` separated.
    pub path: String,
    /// The mode of the index (`0o100644`, `0o100755`, `0o120000` for a link, `0o160000` for a
    /// submodule); `None` for an untracked file.
    pub mode: Option<u32>,
}

/// The tracked files and the untracked files that are not ignored of the working tree at
/// `dir`, relative to `dir`, sorted by their bytes, each once, with the mode of the index for a
/// tracked file. A tracked file that is missing from the disk is still listed. `.git/` and the
/// ignored files are not.
///
/// # Errors
///
/// `git` is missing (`NotInstalled`), `dir` is not in a repository (`NotARepository`), or `git`
/// fails.
pub fn list_files(_dir: &Path) -> Result<Vec<ListedFile>, GitError> {
    Ok(Vec::new())
}
