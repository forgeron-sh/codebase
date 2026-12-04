//! `codebase.lock` and `.codebase/answers.toml` (design/04 sections 5.1, 6 and 9).
//!
//! The lock says which layers a repository was made from, pinned by commit and tree hash, and
//! how each generated file is owned. The answers file says what was answered and the hash of
//! every generated file: the update mission re-renders the old version with the answers and
//! checks it against these hashes before it trusts it as a merge base.
//!
//! Both are written by this crate as plain text in a fixed layout, so that the same inputs give
//! the same bytes on every system.

use std::collections::BTreeMap;

use codebase_tools::{LockedTool, parse_lock, write_lock};
use serde::Deserialize;

use crate::answers::Answer;
use crate::engine::toml_quote;
use crate::error::{Result, TemplateError, codes};
use crate::layer::Ownership;
use crate::render::Rendered;

/// One layer of the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedLayer {
    pub name: String,
    /// Informational: the version in `layer.toml`; the commit and tree pin the layer.
    pub version: String,
    /// The source as it was given (`gh:...`, `git:...`, `path:...`).
    pub source: String,
    /// The tag (or branch) the source named; git sources only.
    pub tag: Option<String>,
    /// The commit that tag was at; git sources only.
    pub commit: Option<String>,
    /// The hash of the tree of the layer: the git tree id for git sources, `sha256:...` of the
    /// files for a `path:` source.
    pub tree: String,
}

/// How a generated file is owned, from the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedFile {
    pub ownership: Ownership,
    pub layers: Vec<String>,
    /// `<layer>:<key path>` of each structured patch.
    pub patches: Vec<String>,
}

/// `codebase.lock`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub layers: Vec<LockedLayer>,
    /// The tools (design/05 section 5), in the order of their names.
    pub tools: Vec<LockedTool>,
    pub files: BTreeMap<String, LockedFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLock {
    version: i64,
    #[serde(default)]
    layer: Vec<RawLayer>,
    /// Only whether there are entries: they are read by `codebase_tools::parse_lock`.
    #[serde(default)]
    tool: Vec<toml::Value>,
    #[serde(default)]
    files: BTreeMap<String, RawFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    name: String,
    version: String,
    source: String,
    tag: Option<String>,
    commit: Option<String>,
    tree: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    ownership: String,
    #[serde(default)]
    layers: Vec<String>,
    #[serde(default)]
    patches: Vec<String>,
}

fn lock_error(file: &str, what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::LOCK,
        format!("`{file}` {what}"),
        "the lock and the answers say how the repository was made (design/04 sections 6 and 9)",
        fix,
    )
}

fn line_of(text: &str, span: Option<std::ops::Range<usize>>) -> Option<usize> {
    span.map(|span| text.get(..span.start).unwrap_or("").matches('\n').count() + 1)
}

fn strings(values: &[String]) -> String {
    let quoted: Vec<String> = values.iter().map(|v| toml_quote(v)).collect();
    format!("[{}]", quoted.join(", "))
}

impl Lock {
    /// The lock of a render: the layers as resolved, and the ownership of every file.
    #[must_use]
    pub fn from_render(layers: Vec<LockedLayer>, rendered: &Rendered) -> Self {
        let files = rendered
            .files
            .iter()
            .map(|(path, file)| {
                (
                    path.clone(),
                    LockedFile {
                        ownership: file.ownership,
                        layers: file.layers.clone(),
                        patches: file
                            .patches
                            .iter()
                            .map(|p| format!("{}:{}", p.layer, p.key))
                            .collect(),
                    },
                )
            })
            .collect();
        Self {
            layers,
            tools: Vec::new(),
            files,
        }
    }

    /// The text of the file.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut blocks = vec!["version = 1\n".to_owned()];
        for layer in &self.layers {
            let mut block = format!(
                "[[layer]]\nname = {}\nversion = {}\nsource = {}\n",
                toml_quote(&layer.name),
                toml_quote(&layer.version),
                toml_quote(&layer.source)
            );
            if let Some(tag) = &layer.tag {
                block.push_str(&format!("tag = {}\n", toml_quote(tag)));
            }
            if let Some(commit) = &layer.commit {
                block.push_str(&format!("commit = {}\n", toml_quote(commit)));
            }
            block.push_str(&format!("tree = {}\n", toml_quote(&layer.tree)));
            blocks.push(block);
        }
        if !self.tools.is_empty() {
            blocks.push(write_lock(&self.tools));
        }
        for (path, file) in &self.files {
            let mut block = format!(
                "[files.{}]\nownership = {}\nlayers = {}\n",
                toml_quote(path),
                toml_quote(file.ownership.as_str()),
                strings(&file.layers)
            );
            if !file.patches.is_empty() {
                block.push_str(&format!("patches = {}\n", strings(&file.patches)));
            }
            blocks.push(block);
        }
        blocks.join("\n")
    }

    /// Reads the text of a lock.
    ///
    /// # Errors
    ///
    /// The text is not a lock of version 1 (`CBK-0411`).
    pub fn parse(text: &str) -> Result<Self> {
        let raw: RawLock = toml::from_str(text).map_err(|error| {
            lock_error(
                "codebase.lock",
                format!("is not a valid lock: {}", error.message()),
                "restore it from git, or run `codebase new` again",
            )
            .at("codebase.lock", text, line_of(text, error.span()))
        })?;
        // The entries are read by the crate that owns their format. A lock with none is not
        // looked at again.
        let tools = if raw.tool.is_empty() {
            Vec::new()
        } else {
            parse_lock(text).map_err(|found| {
                let first = found.first();
                lock_error(
                    "codebase.lock",
                    format!(
                        "has a `[[tool]]` entry that cannot be read: {}",
                        first.map_or("unknown problem", |d| d.what.as_str())
                    ),
                    "restore the lock from git, or run `codebase tool add` again",
                )
                .at(
                    "codebase.lock",
                    text,
                    first
                        .and_then(|d| d.line)
                        .and_then(|l| usize::try_from(l).ok()),
                )
            })?
        };
        if raw.version != 1 {
            return Err(lock_error(
                "codebase.lock",
                format!(
                    "has `version = {}`, this version reads version 1",
                    raw.version
                ),
                "upgrade codebase",
            ));
        }
        let mut files = BTreeMap::new();
        for (path, file) in raw.files {
            let ownership = Ownership::parse(&file.ownership).ok_or_else(|| {
                lock_error(
                    "codebase.lock",
                    format!("gives `{path}` the unknown ownership `{}`", file.ownership),
                    "restore the lock from git",
                )
            })?;
            files.insert(
                path,
                LockedFile {
                    ownership,
                    layers: file.layers,
                    patches: file.patches,
                },
            );
        }
        Ok(Self {
            layers: raw
                .layer
                .into_iter()
                .map(|layer| LockedLayer {
                    name: layer.name,
                    version: layer.version,
                    source: layer.source,
                    tag: layer.tag,
                    commit: layer.commit,
                    tree: layer.tree,
                })
                .collect(),
            tools,
            files,
        })
    }
}

/// What `add` recorded about one project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRecord {
    pub kind: String,
    pub layer: String,
    pub answers: BTreeMap<String, Answer>,
    /// The hash of every generated file of the project, by path from the root.
    pub files: BTreeMap<String, String>,
}

/// `.codebase/answers.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnswersFile {
    pub answers: BTreeMap<String, Answer>,
    /// `sha256:<hex>` of every file `new` generated, by path.
    pub files: BTreeMap<String, String>,
    /// The projects `add` created, by path.
    pub projects: BTreeMap<String, ProjectRecord>,
    /// The tables that `codebase update` kept as the owner's under a key a layer patches, by
    /// file (MIS-0047): `"codebase.toml" = ["tasks.fmt"]`. A table stays the owner's until the
    /// owner deletes it.
    pub kept: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAnswersFile {
    version: i64,
    #[serde(default)]
    answers: BTreeMap<String, toml::Value>,
    #[serde(default)]
    files: BTreeMap<String, String>,
    #[serde(default)]
    project: BTreeMap<String, RawProject>,
    #[serde(default)]
    kept: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProject {
    kind: String,
    layer: String,
    #[serde(default)]
    answers: BTreeMap<String, toml::Value>,
    #[serde(default)]
    files: BTreeMap<String, String>,
}

fn answer_value(answer: &Answer) -> String {
    match answer {
        Answer::Str(text) => toml_quote(text),
        Answer::Bool(value) => value.to_string(),
        Answer::Int(value) => value.to_string(),
        Answer::None => "\"\"".to_owned(),
    }
}

fn bare_or_quoted(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        key.to_owned()
    } else {
        toml_quote(key)
    }
}

fn answer_lines(answers: &BTreeMap<String, Answer>) -> String {
    answers
        .iter()
        .map(|(key, answer)| format!("{} = {}\n", bare_or_quoted(key), answer_value(answer)))
        .collect()
}

fn hash_lines(files: &BTreeMap<String, String>) -> String {
    files
        .iter()
        .map(|(path, hash)| format!("{} = {}\n", toml_quote(path), toml_quote(hash)))
        .collect()
}

fn read_answers(raw: BTreeMap<String, toml::Value>) -> Result<BTreeMap<String, Answer>> {
    let mut out = BTreeMap::new();
    for (key, value) in raw {
        let answer = match value {
            toml::Value::String(text) if text.is_empty() => Answer::None,
            toml::Value::String(text) => Answer::Str(text),
            toml::Value::Boolean(flag) => Answer::Bool(flag),
            toml::Value::Integer(number) => Answer::Int(number),
            toml::Value::Float(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_)
            | toml::Value::Table(_) => {
                return Err(lock_error(
                    ".codebase/answers.toml",
                    format!("holds `{key}`, which is not a string, a boolean or an integer"),
                    "answers are strings, booleans and integers",
                ));
            }
        };
        out.insert(key, answer);
    }
    Ok(out)
}

impl AnswersFile {
    /// The text of the file.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut blocks = vec![
            "version = 1\n".to_owned(),
            format!("[answers]\n{}", answer_lines(&self.answers)),
        ];
        if !self.files.is_empty() {
            blocks.push(format!("[files]\n{}", hash_lines(&self.files)));
        }
        for (path, project) in &self.projects {
            let name = toml_quote(path);
            blocks.push(format!(
                "[project.{name}]\nkind = {}\nlayer = {}\n",
                toml_quote(&project.kind),
                toml_quote(&project.layer)
            ));
            if !project.answers.is_empty() {
                blocks.push(format!(
                    "[project.{name}.answers]\n{}",
                    answer_lines(&project.answers)
                ));
            }
            if !project.files.is_empty() {
                blocks.push(format!(
                    "[project.{name}.files]\n{}",
                    hash_lines(&project.files)
                ));
            }
        }
        let kept: String = self
            .kept
            .iter()
            .filter(|(_, tables)| !tables.is_empty())
            .map(|(path, tables)| format!("{} = {}\n", toml_quote(path), strings(tables)))
            .collect();
        if !kept.is_empty() {
            blocks.push(format!("[kept]\n{kept}"));
        }
        blocks.join("\n")
    }

    /// Reads the text of an answers file.
    ///
    /// # Errors
    ///
    /// The text is not an answers file of version 1 (`CBK-0411`).
    pub fn parse(text: &str) -> Result<Self> {
        let raw: RawAnswersFile = toml::from_str(text).map_err(|error| {
            lock_error(
                ".codebase/answers.toml",
                format!("is not a valid answers file: {}", error.message()),
                "restore it from git, or run `codebase new` again",
            )
            .at(".codebase/answers.toml", text, line_of(text, error.span()))
        })?;
        if raw.version != 1 {
            return Err(lock_error(
                ".codebase/answers.toml",
                format!(
                    "has `version = {}`, this version reads version 1",
                    raw.version
                ),
                "upgrade codebase",
            ));
        }
        let mut projects = BTreeMap::new();
        for (path, project) in raw.project {
            projects.insert(
                path,
                ProjectRecord {
                    kind: project.kind,
                    layer: project.layer,
                    answers: read_answers(project.answers)?,
                    files: project.files,
                },
            );
        }
        Ok(Self {
            answers: read_answers(raw.answers)?,
            files: raw.files,
            projects,
            kept: raw
                .kept
                .into_iter()
                .filter(|(_, tables)| !tables.is_empty())
                .collect(),
        })
    }
}
