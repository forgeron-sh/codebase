//! Running migrations (design/04 section 8, MIS-0013): which ones apply between two versions of
//! a layer ([`select`]) and what their steps do to the tree ([`run_migrations`]).
//!
//! Everything happens in memory, on a [`Workspace`] that sees the working tree through the
//! changes made so far. Nothing is written here: the caller writes the changes when the whole
//! update has been computed, so a step that fails leaves the repository as it was.

use std::collections::{BTreeMap, BTreeSet};

use codebase_template::{
    Layer, Migration, Phase, ProjectRecord, Step, TemplateError, Version, codes, json_set,
    replace_regex, toml_set,
};

use crate::Result;
use crate::plan::WorkingTree;

/// The files below a directory of the working tree: `/` paths relative to the root.
pub type Listing<'a> = &'a dyn Fn(&str) -> std::result::Result<Vec<String>, String>;

/// The working tree as migrations see it: what is on disk, and the changes made so far.
pub struct Workspace<'a> {
    disk: &'a dyn WorkingTree,
    list: Listing<'a>,
    changes: BTreeMap<String, Option<Vec<u8>>>,
}

impl<'a> Workspace<'a> {
    #[must_use]
    pub fn new(disk: &'a dyn WorkingTree, list: Listing<'a>) -> Self {
        Self {
            disk,
            list,
            changes: BTreeMap::new(),
        }
    }

    /// The paths that differ from the disk: `Some` is the new content, `None` a file that is
    /// gone. Sorted by path.
    #[must_use]
    pub fn changes(&self) -> &BTreeMap<String, Option<Vec<u8>>> {
        &self.changes
    }

    /// The content of a file as the workspace has it.
    ///
    /// # Errors
    ///
    /// The file cannot be read; the text says why.
    pub fn get(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String> {
        match self.changes.get(path) {
            Some(change) => Ok(change.clone()),
            None => self.disk.read(path),
        }
    }

    /// Sets a file (`None` removes it). A path that ends up as it is on disk is not a change.
    ///
    /// # Errors
    ///
    /// The file on disk cannot be read.
    pub fn put(&mut self, path: &str, content: Option<Vec<u8>>) -> std::result::Result<(), String> {
        if self.disk.read(path)? == content {
            self.changes.remove(path);
        } else {
            self.changes.insert(path.to_owned(), content);
        }
        Ok(())
    }

    /// The files at or below `dir` (not `dir` itself when it is a file), sorted.
    fn files_under(&self, dir: &str) -> std::result::Result<Vec<String>, String> {
        let prefix = format!("{dir}/");
        let mut found: BTreeSet<String> = (self.list)(dir)?.into_iter().collect();
        for (path, change) in &self.changes {
            if path.starts_with(&prefix) {
                if change.is_some() {
                    found.insert(path.clone());
                } else {
                    found.remove(path);
                }
            }
        }
        found.retain(|path| match self.changes.get(path) {
            Some(change) => change.is_some(),
            None => true,
        });
        Ok(found.into_iter().collect())
    }

    /// A file that is in the way of `path`: one of its parent directories is a file.
    fn blocked_by_file(&self, path: &str) -> std::result::Result<Option<String>, String> {
        let mut parent = String::new();
        let segments: Vec<&str> = path.split('/').collect();
        for segment in segments.iter().take(segments.len().saturating_sub(1)) {
            if !parent.is_empty() {
                parent.push('/');
            }
            parent.push_str(segment);
            if self.get(&parent)?.is_some() {
                return Ok(Some(parent));
            }
        }
        Ok(None)
    }
}

impl WorkingTree for Workspace<'_> {
    fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String> {
        self.get(path)
    }
}

/// A migration chosen to run, and the layer it comes from.
#[derive(Clone, Copy, Debug)]
pub struct Selected<'a> {
    pub layer: &'a str,
    pub migration: &'a Migration,
}

impl Selected<'_> {
    /// `base/2.0.0/move-support`.
    #[must_use]
    pub fn name(&self) -> String {
        format!(
            "{}/{}/{}",
            self.layer, self.migration.version, self.migration.id
        )
    }
}

/// One step that changed something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    /// `base/2.0.0/move-support`.
    pub migration: String,
    /// The path the line is sorted under: the first path the step names.
    pub path: String,
    /// `move a to b`, `toml_set codebase.toml agents.aliases`.
    pub what: String,
}

/// The migrations of the `new` layers that apply when `old` (layer name and version) become
/// the new layers, for one phase: for each layer whose version goes up, the migrations of its
/// new version whose directory version is above the old version of the layer and not above its
/// new version, and whose `from` matches the old version. Layers in the order of `new`, then
/// by version, then by id.
///
/// # Errors
///
/// A layer with migrations to consider has a version that is not `X.Y.Z` (`CBK-0400`).
pub fn select<'a>(
    old: &[(&str, &str)],
    new: &'a [Layer],
    phase: Phase,
) -> Result<Vec<Selected<'a>>> {
    let mut chosen = Vec::new();
    for layer in new {
        let Some((_, before)) = old.iter().find(|(name, _)| *name == layer.name()) else {
            continue;
        };
        if layer.migrations().is_empty() || *before == layer.version() {
            continue;
        }
        let version = |text: &str| {
            Version::parse(text).ok_or_else(|| {
                TemplateError::new(
                    codes::LAYER,
                    format!(
                        "layer `{}` has the version `{text}`, which is not `X.Y.Z`",
                        layer.name()
                    ),
                    "migrations are chosen by comparing the versions of a layer as semantic versions",
                    "write the `version` of `layer.toml` with three numbers, like `2.0.0`",
                )
            })
        };
        let (from, to) = (version(before)?, version(layer.version())?);
        let mut migrations: Vec<&Migration> = layer
            .migrations()
            .iter()
            .filter(|m| {
                m.phase == phase
                    && from < m.version
                    && m.version <= to
                    && m.from
                        .as_ref()
                        .is_none_or(|from_old| from_old.matches(from))
            })
            .collect();
        migrations.sort_by(|a, b| (a.version, &a.id).cmp(&(b.version, &b.id)));
        chosen.extend(migrations.into_iter().map(|migration| Selected {
            layer: layer.name(),
            migration,
        }));
    }
    Ok(chosen)
}

fn failed(selected: &Selected<'_>, number: usize, step: &Step, message: &str) -> TemplateError {
    TemplateError::new(
        codes::STEP_FAILED,
        format!(
            "step {number} (`{}`) of migration `{}` of layer `{}` cannot apply: {message}",
            step.op(),
            selected.migration.file,
            selected.layer
        ),
        "a migration that cannot apply stops the update before anything is written",
        "fix the file the message names, or report the migration to the maintainers of the layer; the repository was not changed",
    )
}

fn text_file(workspace: &Workspace<'_>, file: &str) -> std::result::Result<String, String> {
    let bytes = workspace
        .get(file)?
        .ok_or_else(|| format!("`{file}` does not exist"))?;
    String::from_utf8(bytes).map_err(|_| format!("`{file}` is not UTF-8 text"))
}

fn move_files(
    workspace: &mut Workspace<'_>,
    from: &str,
    to: &str,
) -> std::result::Result<bool, String> {
    if from == to {
        return Ok(false);
    }
    if to.starts_with(&format!("{from}/")) {
        return Err(format!("`{to}` is inside `{from}`"));
    }
    if let Some(parent) = workspace.blocked_by_file(to)? {
        return Err(format!(
            "`{parent}` is a file, so `{to}` cannot be inside it"
        ));
    }
    if let Some(bytes) = workspace.get(from)? {
        if !workspace.files_under(to)?.is_empty() {
            return Err(format!("`{to}` is a directory"));
        }
        match workspace.get(to)? {
            Some(existing) if existing != bytes => {
                return Err(format!(
                    "`{to}` exists and is not the same file as `{from}`"
                ));
            }
            Some(_) | None => {}
        }
        workspace.put(to, Some(bytes))?;
        workspace.put(from, None)?;
        return Ok(true);
    }
    let files = workspace.files_under(from)?;
    if files.is_empty() {
        return Ok(false);
    }
    if workspace.get(to)?.is_some() {
        return Err(format!("`{to}` is a file"));
    }
    let mut moves = Vec::new();
    for file in &files {
        let rest = file.strip_prefix(&format!("{from}/")).unwrap_or(file);
        let target = format!("{to}/{rest}");
        let bytes = workspace.get(file)?.unwrap_or_default();
        match workspace.get(&target)? {
            Some(existing) if existing != bytes => {
                return Err(format!(
                    "`{target}` exists and is not the same file as `{file}`"
                ));
            }
            Some(_) | None => moves.push((file.clone(), target, bytes)),
        }
    }
    for (file, target, bytes) in moves {
        workspace.put(&target, Some(bytes))?;
        workspace.put(&file, None)?;
    }
    Ok(true)
}

fn delete_files(workspace: &mut Workspace<'_>, path: &str) -> std::result::Result<bool, String> {
    let mut changed = false;
    if workspace.get(path)?.is_some() {
        workspace.put(path, None)?;
        changed = true;
    }
    for file in workspace.files_under(path)? {
        workspace.put(&file, None)?;
        changed = true;
    }
    Ok(changed)
}

fn rename_project(
    workspace: &mut Workspace<'_>,
    projects: &mut BTreeMap<String, ProjectRecord>,
    from: &str,
    to: &str,
) -> std::result::Result<bool, String> {
    if from == to || !projects.contains_key(from) {
        // Nothing to rename: the project is not there, or was renamed already.
        return Ok(false);
    }
    if projects.contains_key(to) {
        return Err(format!("`{to}` is already a project"));
    }
    if workspace.get(to)?.is_some() || !workspace.files_under(to)?.is_empty() {
        return Err(format!("the directory `{to}` already exists"));
    }
    move_files(workspace, from, to)?;
    if let Some(mut record) = projects.remove(from) {
        let prefix = format!("{from}/");
        record.files = std::mem::take(&mut record.files)
            .into_iter()
            .map(|(path, hash)| match path.strip_prefix(&prefix) {
                Some(rest) => (format!("{to}/{rest}"), hash),
                None => (path, hash),
            })
            .collect();
        projects.insert(to.to_owned(), record);
    }
    Ok(true)
}

fn apply_step(
    workspace: &mut Workspace<'_>,
    projects: &mut BTreeMap<String, ProjectRecord>,
    step: &Step,
) -> std::result::Result<Option<(String, String)>, String> {
    let (changed, path, what) = match step {
        Step::Move { from, to } => (
            move_files(workspace, from, to)?,
            from,
            format!("move {from} to {to}"),
        ),
        Step::Delete { path } => (
            delete_files(workspace, path)?,
            path,
            format!("delete {path}"),
        ),
        Step::TomlSet { file, path, value } => {
            let text = text_file(workspace, file)?;
            let edited = toml_set(&text, path, value).map_err(|e| format!("`{file}`: {e}"))?;
            let changed = match edited {
                Some(new) => {
                    workspace.put(file, Some(new.into_bytes()))?;
                    true
                }
                None => false,
            };
            (changed, file, format!("toml_set {file} {path}"))
        }
        Step::JsonSet { file, path, value } => {
            let text = text_file(workspace, file)?;
            let edited = json_set(&text, path, value).map_err(|e| format!("`{file}`: {e}"))?;
            let changed = match edited {
                Some(new) => {
                    workspace.put(file, Some(new.into_bytes()))?;
                    true
                }
                None => false,
            };
            (changed, file, format!("json_set {file} {path}"))
        }
        Step::ReplaceRegex {
            file,
            pattern,
            replacement,
        } => {
            let text = text_file(workspace, file)?;
            let edited = replace_regex(&text, pattern, replacement)?;
            let changed = match edited {
                Some(new) => {
                    workspace.put(file, Some(new.into_bytes()))?;
                    true
                }
                None => false,
            };
            (changed, file, format!("replace_regex {file}"))
        }
        Step::RenameProject { from, to } => (
            rename_project(workspace, projects, from, to)?,
            from,
            format!("rename_project {from} to {to}"),
        ),
    };
    Ok(changed.then(|| (path.clone(), what)))
}

/// Applies the steps of `migrations`, in order, to `workspace`. `projects` is the record of the
/// projects (`.codebase/answers.toml`), which `rename_project` renames. A step that has nothing
/// to do is not reported. After an error the workspace and the record are not to be used.
///
/// # Errors
///
/// A step cannot apply (`CBK-0420`): the message names the migration file, the layer and the
/// step.
pub fn run_migrations(
    workspace: &mut Workspace<'_>,
    migrations: &[Selected<'_>],
    projects: &mut BTreeMap<String, ProjectRecord>,
) -> Result<Vec<Executed>> {
    let mut executed = Vec::new();
    for selected in migrations {
        for (index, step) in selected.migration.steps.iter().enumerate() {
            let done = apply_step(workspace, projects, step)
                .map_err(|message| failed(selected, index + 1, step, &message))?;
            if let Some((path, what)) = done {
                executed.push(Executed {
                    migration: selected.name(),
                    path,
                    what,
                });
            }
        }
    }
    Ok(executed)
}
