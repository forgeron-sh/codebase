//! Running migrations (design/04 section 8, MIS-0013).
//!
//! A migration is data: [`select`] picks the ones that apply between the old and the new
//! version of a layer, and [`run`] applies their steps to a [`Tree`], the working tree held in
//! memory over a [`Files`] that reads the disk. Nothing is written here: the caller writes the
//! [`Tree::changes`] once the whole update is computed, so a step that cannot apply leaves the
//! repository as it was.
//!
//! Every step is idempotent: applying a migration to its own result changes nothing, and a
//! step that changed nothing is not reported.

use std::collections::{BTreeMap, BTreeSet};

use codebase_template::{Layer, Migration, Phase};

use crate::Result;

/// The files a migration reads, by path relative to the root, written with `/`.
pub trait Files {
    /// The bytes of a regular file; `Ok(None)` when there is none (a directory included).
    ///
    /// # Errors
    ///
    /// The file exists and cannot be read; the text says why.
    fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String>;

    /// The regular files under the directory `dir` (at any depth), as paths from the root.
    /// Empty when `dir` is not a directory.
    ///
    /// # Errors
    ///
    /// The directory cannot be read.
    fn list(&self, dir: &str) -> std::result::Result<Vec<String>, String>;

    /// Refuses a path a step may not read or write, for a reason the files know and the
    /// path alone does not say (a symbolic link on the way, for the disk).
    ///
    /// # Errors
    ///
    /// The text says why the path is refused.
    fn check(&self, _path: &str) -> std::result::Result<(), String> {
        Ok(())
    }
}

impl Files for BTreeMap<String, Vec<u8>> {
    fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String> {
        Ok(self.get(path).cloned())
    }

    fn list(&self, dir: &str) -> std::result::Result<Vec<String>, String> {
        let prefix = format!("{dir}/");
        Ok(self
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect())
    }
}

/// The working tree in memory: the files as they are, and what migrations changed.
pub struct Tree<'a> {
    base: &'a dyn Files,
    edits: BTreeMap<String, Option<Vec<u8>>>,
}

impl<'a> Tree<'a> {
    #[must_use]
    pub fn new(base: &'a dyn Files) -> Self {
        Self {
            base,
            edits: BTreeMap::new(),
        }
    }

    /// The file `path`: the edited one, else the one of the files.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String> {
        match self.edits.get(path) {
            Some(edit) => Ok(edit.clone()),
            None => self.base.read(path),
        }
    }

    /// The files under `dir`, sorted, edits included.
    ///
    /// # Errors
    ///
    /// The directory cannot be read.
    pub fn list(&self, dir: &str) -> std::result::Result<Vec<String>, String> {
        let prefix = format!("{dir}/");
        let mut paths: BTreeSet<String> = self.base.list(dir)?.into_iter().collect();
        for (path, edit) in &self.edits {
            if path.starts_with(&prefix) {
                if edit.is_some() {
                    paths.insert(path.clone());
                } else {
                    paths.remove(path);
                }
            }
        }
        Ok(paths.into_iter().collect())
    }

    /// Sets the content of a file.
    pub fn write(&mut self, path: &str, bytes: Vec<u8>) {
        self.edits.insert(path.to_owned(), Some(bytes));
    }

    /// Removes a file.
    pub fn remove(&mut self, path: &str) {
        self.edits.insert(path.to_owned(), None);
    }

    /// Whether a file was written or removed in this tree.
    #[must_use]
    pub fn is_edited(&self, path: &str) -> bool {
        self.edits.contains_key(path)
    }

    /// What differs from the files: `Some(bytes)` is a file to write, `None` a file to remove.
    ///
    /// # Errors
    ///
    /// A file cannot be read.
    pub fn changes(&self) -> std::result::Result<BTreeMap<String, Option<Vec<u8>>>, String> {
        let mut out = BTreeMap::new();
        for (path, edit) in &self.edits {
            if self.base.read(path)? != *edit {
                out.insert(path.clone(), edit.clone());
            }
        }
        Ok(out)
    }

    /// Every path a migration wrote or removed.
    pub fn touched(&self) -> impl Iterator<Item = &str> {
        self.edits.keys().map(String::as_str)
    }
}

/// A layer that goes to a new version: the new layer, and the version the repository had.
pub struct LayerChange<'a> {
    pub layer: &'a Layer,
    pub old_version: &'a str,
}

/// A migration that applies to this update.
#[derive(Clone, Copy)]
pub struct Selected<'a> {
    pub layer: &'a str,
    pub migration: &'a Migration,
}

impl Selected<'_> {
    /// `base/2.0.0/rename-support`: what a `migrated` line names.
    #[must_use]
    pub fn origin(&self) -> String {
        format!(
            "{}/{}/{}",
            self.layer, self.migration.version, self.migration.id
        )
    }
}

/// A step that changed something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    /// The path the line sorts by: where the step starts.
    pub path: String,
    /// What the step did, without the origin: `a.md moved to b.md`.
    pub what: String,
    /// `base/2.0.0/rename-support`.
    pub origin: String,
}

/// The migrations of the layers that change version, in the order they run.
///
/// # Errors
///
/// Not implemented yet.
pub fn select<'a>(_changes: &[LayerChange<'a>]) -> Result<Vec<Selected<'a>>> {
    Ok(Vec::new())
}

/// Runs the steps of the selected migrations of `phase` on `tree`.
///
/// # Errors
///
/// Not implemented yet.
pub fn run(
    _tree: &mut Tree<'_>,
    _selected: &[Selected<'_>],
    _phase: Phase,
) -> Result<Vec<Executed>> {
    Ok(Vec::new())
}
