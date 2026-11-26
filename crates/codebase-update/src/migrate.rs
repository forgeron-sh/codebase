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

use codebase_template::{
    AnswersFile, Layer, Migration, Phase, Step, TemplateError, Version, codes, replace_text,
    set_json_key, set_toml_key,
};

use crate::Result;

/// Where the answers of the repository are recorded; `rename_project` edits it.
const ANSWERS_FILE: &str = ".codebase/answers.toml";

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

fn step_error(selected: &Selected<'_>, index: usize, step: &Step, why: &str) -> TemplateError {
    TemplateError::new(
        codes::MIGRATION_STEP,
        format!(
            "migration `{}` of layer `{}` cannot apply its step {} (`{}`): {why}",
            selected.migration.file,
            selected.layer,
            index + 1,
            step.op()
        ),
        "a step that cannot apply stops the update before anything is written, so that the repository is never left half migrated",
        "fix the repository so that the step can apply (see the reason), or ask the maintainers of the layer; nothing was changed",
    )
}

/// The migrations of the layers that change version, in the order they run: the layers in the
/// order given, then by version, then by id (design/04 section 8, MIS-0013). A migration is
/// selected when `old < version <= new` and its `from`, when it has one, matches the old
/// version.
///
/// # Errors
///
/// A layer with migrations has a version that is not `X.Y.Z` (`CBK-0420`).
pub fn select<'a>(changes: &[LayerChange<'a>]) -> Result<Vec<Selected<'a>>> {
    let mut selected = Vec::new();
    for change in changes {
        let migrations = change.layer.migrations();
        if migrations.is_empty() {
            continue;
        }
        let versions = (
            Version::parse(change.old_version),
            Version::parse(change.layer.version()),
        );
        let (Some(old), Some(new)) = versions else {
            return Err(TemplateError::new(
                codes::MIGRATION_STEP,
                format!(
                    "layer `{}` has migrations, but its versions `{}` and `{}` are not `X.Y.Z`",
                    change.layer.name(),
                    change.old_version,
                    change.layer.version()
                ),
                "migrations are chosen by comparing the old and the new version of the layer as semantic versions",
                "set `version` in `layer.toml` to three numbers, like `2.0.0`",
            ));
        };
        for migration in migrations {
            let in_range = old < migration.version && migration.version <= new;
            let from_holds = migration
                .from
                .as_ref()
                .is_none_or(|requirement| requirement.matches(&old));
            if in_range && from_holds {
                selected.push(Selected {
                    layer: change.layer.name(),
                    migration,
                });
            }
        }
    }
    Ok(selected)
}

/// Runs the steps of the selected migrations of `phase` on `tree`, in the order given. Returns
/// the steps that changed something.
///
/// # Errors
///
/// A step cannot apply: the message names the layer, the file of the migration and the step
/// (`CBK-0420`). The tree is then half edited and must be dropped.
pub fn run(tree: &mut Tree<'_>, selected: &[Selected<'_>], phase: Phase) -> Result<Vec<Executed>> {
    let mut done = Vec::new();
    for one in selected.iter().filter(|s| s.migration.phase == phase) {
        for (index, step) in one.migration.steps.iter().enumerate() {
            let outcome = apply(tree, step).map_err(|why| step_error(one, index, step, &why))?;
            if let Some((path, what)) = outcome {
                done.push(Executed {
                    path,
                    what,
                    origin: one.origin(),
                });
            }
        }
    }
    Ok(done)
}

/// Applies one step; `Some((path, what))` when it changed something.
fn apply(
    tree: &mut Tree<'_>,
    step: &Step,
) -> std::result::Result<Option<(String, String)>, String> {
    Ok(match step {
        Step::Move { from, to } => {
            move_files(tree, from, to)?.then(|| (from.clone(), format!("{from} moved to {to}")))
        }
        Step::Delete { path } => {
            delete(tree, path)?.then(|| (path.clone(), format!("{path} deleted")))
        }
        Step::TomlSet { file, path, value } => {
            edit(tree, file, |text| set_toml_key(text, path, value))?
                .then(|| (file.clone(), format!("{file} set {path}")))
        }
        Step::JsonSet { file, path, value } => {
            edit(tree, file, |text| set_json_key(text, path, value))?
                .then(|| (file.clone(), format!("{file} set {path}")))
        }
        Step::ReplaceRegex {
            file,
            pattern,
            replacement,
        } => edit(tree, file, |text| replace_text(text, pattern, replacement))?
            .then(|| (file.clone(), format!("{file} text replaced"))),
        Step::RenameProject { from, to } => rename_project(tree, from, to)?
            .then(|| (from.clone(), format!("{from} renamed to {to}"))),
    })
}

/// A file must not be where a directory is, nor below a file.
fn ensure_free(tree: &Tree<'_>, path: &str) -> std::result::Result<(), String> {
    let mut ancestor = String::new();
    let segments: Vec<&str> = path.split('/').collect();
    let parents = segments.len().saturating_sub(1);
    for segment in segments.iter().take(parents) {
        if !ancestor.is_empty() {
            ancestor.push('/');
        }
        ancestor.push_str(segment);
        if tree.read(&ancestor)?.is_some() {
            return Err(format!(
                "`{ancestor}` is a file, so `{path}` cannot be below it"
            ));
        }
    }
    if !tree.list(path)?.is_empty() {
        return Err(format!("`{path}` is a directory"));
    }
    Ok(())
}

/// The files that make up `path`: the file itself, or everything below it.
fn members(tree: &Tree<'_>, path: &str) -> std::result::Result<Vec<String>, String> {
    if tree.read(path)?.is_some() {
        return Ok(vec![path.to_owned()]);
    }
    tree.list(path)
}

fn move_files(tree: &mut Tree<'_>, from: &str, to: &str) -> std::result::Result<bool, String> {
    tree.base.check(from)?;
    tree.base.check(to)?;
    let sources = members(tree, from)?;
    // Nothing at `from`: it was moved already, or never was there.
    if sources.is_empty() {
        return Ok(false);
    }
    let mut pairs = Vec::new();
    for source in sources {
        let destination = match source.strip_prefix(&format!("{from}/")) {
            Some(rest) => format!("{to}/{rest}"),
            None => to.to_owned(),
        };
        tree.base.check(&destination)?;
        let bytes = tree.read(&source)?;
        match tree.read(&destination)? {
            Some(existing) if Some(&existing) != bytes.as_ref() => {
                return Err(format!(
                    "`{destination}` already exists with other content, so `{source}` cannot be moved onto it"
                ));
            }
            Some(_) => {}
            None => ensure_free(tree, &destination)?,
        }
        pairs.push((source, destination, bytes.unwrap_or_default()));
    }
    for (source, _, _) in &pairs {
        tree.remove(source);
    }
    for (_, destination, bytes) in pairs {
        tree.write(&destination, bytes);
    }
    Ok(true)
}

fn delete(tree: &mut Tree<'_>, path: &str) -> std::result::Result<bool, String> {
    tree.base.check(path)?;
    let files = members(tree, path)?;
    for file in &files {
        tree.remove(file);
    }
    Ok(!files.is_empty())
}

/// Reads `file` as text, lets `change` edit it, and writes the result when it changed.
fn edit(
    tree: &mut Tree<'_>,
    file: &str,
    change: impl FnOnce(&str) -> std::result::Result<Option<String>, String>,
) -> std::result::Result<bool, String> {
    tree.base.check(file)?;
    let bytes = tree
        .read(file)?
        .ok_or_else(|| format!("`{file}` does not exist"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("`{file}` is not UTF-8 text"))?;
    match change(text).map_err(|why| format!("`{file}`: {why}"))? {
        Some(new) => {
            tree.write(file, new.into_bytes());
            Ok(true)
        }
        None => Ok(false),
    }
}

fn rename_project(tree: &mut Tree<'_>, from: &str, to: &str) -> std::result::Result<bool, String> {
    tree.base.check(from)?;
    tree.base.check(to)?;
    let bytes = tree
        .read(ANSWERS_FILE)?
        .ok_or_else(|| format!("`{ANSWERS_FILE}` does not exist, so no project is recorded"))?;
    let text =
        std::str::from_utf8(&bytes).map_err(|_| format!("`{ANSWERS_FILE}` is not UTF-8 text"))?;
    let mut record = AnswersFile::parse(text).map_err(|error| error.diagnostic.what)?;
    let recorded_from = record.projects.contains_key(from);
    let recorded_to = record.projects.contains_key(to);
    if !recorded_from && !recorded_to {
        return Err(format!("`{ANSWERS_FILE}` records no project `{from}`"));
    }
    if recorded_from && recorded_to {
        return Err(format!("`{to}` is already a project in `{ANSWERS_FILE}`"));
    }
    let mut changed = false;
    let there = tree.list(from)?;
    if !there.is_empty() {
        if !tree.list(to)?.is_empty() || tree.read(to)?.is_some() {
            return Err(format!("the directory `{to}` already exists"));
        }
        move_files(tree, from, to)?;
        changed = true;
    }
    if let Some(mut project) = record.projects.remove(from) {
        let prefix = format!("{from}/");
        project.files = std::mem::take(&mut project.files)
            .into_iter()
            .map(|(path, hash)| match path.strip_prefix(&prefix) {
                Some(rest) => (format!("{to}/{rest}"), hash),
                None => (path, hash),
            })
            .collect();
        record.projects.insert(to.to_owned(), project);
        tree.write(ANSWERS_FILE, record.to_toml().into_bytes());
        changed = true;
    }
    Ok(changed)
}
