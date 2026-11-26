//! Migrations (design/04 section 8): files `migrations/v<X.Y.Z>/<id>.toml` of a layer, made of
//! data steps. They are read and checked when the layer is loaded, so that a layer with a bad
//! migration is refused whenever it is resolved, not when an update happens to run it.
//!
//! This module only reads the format. Running the steps is the job of `codebase-update`; the
//! format-preserving edits it needs live in [`crate::set_toml_key`], [`crate::set_json_key`]
//! and [`crate::replace_text`].

use std::collections::BTreeMap;
use std::fmt;

use regex::Regex;
use serde::Deserialize;

use crate::error::{Result, TemplateError, codes};

/// A version `X.Y.Z`: the version of a layer, or the directory a migration is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// `1.2.3`: three numbers without leading zeros. A pre-release or build part is not
    /// accepted: the versions of layers are releases.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let mut number = || -> Option<u64> {
            let part = parts.next()?;
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            if !digits || (part.len() > 1 && part.starts_with('0')) {
                return None;
            }
            part.parse().ok()
        };
        let version = Self {
            major: number()?,
            minor: number()?,
            patch: number()?,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comparator {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
}

/// A requirement on the old version of a layer: comparators `<`, `<=`, `>`, `>=`, `=` joined
/// by `,`, all of which must hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    text: String,
    comparators: Vec<(Comparator, Version)>,
}

impl Requirement {
    /// # Errors
    ///
    /// The text, which says what is wrong with it.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let mut comparators = Vec::new();
        for part in text.split(',') {
            let part = part.trim();
            let (comparator, rest) = if let Some(rest) = part.strip_prefix("<=") {
                (Comparator::LessEqual, rest)
            } else if let Some(rest) = part.strip_prefix(">=") {
                (Comparator::GreaterEqual, rest)
            } else if let Some(rest) = part.strip_prefix('<') {
                (Comparator::Less, rest)
            } else if let Some(rest) = part.strip_prefix('>') {
                (Comparator::Greater, rest)
            } else if let Some(rest) = part.strip_prefix('=') {
                (Comparator::Equal, rest)
            } else {
                return Err(format!(
                    "`{part}` does not start with `<`, `<=`, `>`, `>=` or `=`"
                ));
            };
            let version = Version::parse(rest.trim())
                .ok_or_else(|| format!("`{}` is not a version `X.Y.Z`", rest.trim()))?;
            comparators.push((comparator, version));
        }
        Ok(Self {
            text: text.trim().to_owned(),
            comparators,
        })
    }

    /// Whether `version` satisfies every comparator.
    #[must_use]
    pub fn matches(&self, version: &Version) -> bool {
        self.comparators
            .iter()
            .all(|(comparator, bound)| match comparator {
                Comparator::Less => version < bound,
                Comparator::LessEqual => version <= bound,
                Comparator::Greater => version > bound,
                Comparator::GreaterEqual => version >= bound,
                Comparator::Equal => version == bound,
            })
    }
}

impl fmt::Display for Requirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// When a migration runs, relative to the merge of the update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// On the working tree, before the layers are merged into it.
    Before,
    /// On the merged result.
    After,
}

impl Phase {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// One step of a migration. Paths are relative to the repository root and use `/`.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Moves a file or a directory.
    Move { from: String, to: String },
    /// Deletes a file or a directory.
    Delete { path: String },
    /// Sets a key of a TOML file. `path` is a dotted key path.
    TomlSet {
        file: String,
        path: String,
        value: toml::Value,
    },
    /// Sets a key of a JSON file. `path` is a dotted key path.
    JsonSet {
        file: String,
        path: String,
        value: toml::Value,
    },
    /// Replaces every match of a regular expression in a text file.
    ReplaceRegex {
        file: String,
        pattern: String,
        replacement: String,
    },
    /// Moves the directory of a project and renames its record in `.codebase/answers.toml`.
    RenameProject { from: String, to: String },
}

impl Step {
    /// The name of the operation, as written in `op`.
    #[must_use]
    pub fn op(&self) -> &'static str {
        match self {
            Self::Move { .. } => "move",
            Self::Delete { .. } => "delete",
            Self::TomlSet { .. } => "toml_set",
            Self::JsonSet { .. } => "json_set",
            Self::ReplaceRegex { .. } => "replace_regex",
            Self::RenameProject { .. } => "rename_project",
        }
    }
}

/// A migration of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Migration {
    pub id: String,
    /// The version of the directory the file is in.
    pub version: Version,
    /// A requirement on the old version of the layer; the migration runs only when it holds.
    pub from: Option<Requirement>,
    pub phase: Phase,
    pub steps: Vec<Step>,
    /// The path of the file in the layer: `migrations/v2.0.0/<id>.toml`.
    pub file: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMigration {
    id: String,
    from: Option<String>,
    phase: Option<String>,
    #[serde(default)]
    step: Vec<RawStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    op: String,
    from: Option<String>,
    to: Option<String>,
    path: Option<String>,
    file: Option<String>,
    value: Option<toml::Value>,
    pattern: Option<String>,
    replacement: Option<String>,
}

fn invalid(file: &str, text: &str, line: Option<usize>, what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::LAYER,
        format!("migration `{file}` {what}"),
        "a migration is data: `id`, `from`, `phase` and `[[step]]` tables with the keys of their operation (design/04 section 8)",
        fix,
    )
    .at(file, text, line)
}

/// Where a section of the text starts.
enum Section {
    Top,
    Step(usize),
    Other,
}

/// The 1-based line of `key` in the top level of the text (`step` is `None`), or in the
/// `step`th `[[step]]` table (0-based).
fn key_line(text: &str, step: Option<usize>, key: &str) -> Option<usize> {
    let mut section = Section::Top;
    let mut seen = 0usize;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let name = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
            if trimmed.starts_with("[[") && name == "step" {
                section = Section::Step(seen);
                seen += 1;
            } else {
                section = Section::Other;
            }
            continue;
        }
        let here = match (&section, step) {
            (Section::Top, None) => true,
            (Section::Step(n), Some(wanted)) => *n == wanted,
            (Section::Top | Section::Step(_) | Section::Other, _) => false,
        };
        if here
            && let Some(rest) = trimmed.strip_prefix(key)
            && rest.trim_start().starts_with('=')
        {
            return Some(index + 1);
        }
    }
    None
}

/// Why a path of a step is refused, if it is: absolute, with `..`, under `.git/` or under
/// `.codebase/update/` (design/04 section 8, MIS-0013). The comparison ignores case and the
/// trailing dots and spaces that Windows drops, because `.GIT.` is `.git` there.
fn path_problem(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return Some("is empty");
    }
    if path.starts_with('/') {
        return Some("is absolute; write it relative to the repository root");
    }
    if path.contains('\\') {
        return Some("has a `\\`; write paths with `/`");
    }
    if path.contains(':') || path.chars().any(char::is_control) {
        return Some("has a character that is not allowed in a path of a migration");
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Some("has an empty segment (`//` or a trailing `/`)");
    }
    if segments.contains(&"..") {
        return Some("has a `..` segment");
    }
    if segments.contains(&".") {
        return Some("has a `.` segment");
    }
    let name = |segment: &str| segment.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    if segments
        .iter()
        .any(|segment| matches!(name(segment).as_str(), ".git" | "git~1"))
    {
        return Some("is inside `.git/`, which a migration never touches");
    }
    if let [first, second, ..] = segments.as_slice()
        && name(first) == ".codebase"
        && name(second) == "update"
    {
        return Some("is inside `.codebase/update/`, the state of an update in progress");
    }
    None
}

fn key_path_problem(path: &str) -> Option<&'static str> {
    if path.is_empty() || path.split('.').any(str::is_empty) {
        Some("is not a dotted key path (`a.b.c`)")
    } else {
        None
    }
}

fn has_datetime(value: &toml::Value) -> bool {
    match value {
        toml::Value::Datetime(_) => true,
        toml::Value::Array(items) => items.iter().any(has_datetime),
        toml::Value::Table(table) => table.values().any(has_datetime),
        toml::Value::String(_)
        | toml::Value::Integer(_)
        | toml::Value::Float(_)
        | toml::Value::Boolean(_) => false,
    }
}

impl Migration {
    /// Reads the migration `text` of `file` (the path shown in errors) that lives in the
    /// directory of `version`. The caller checks that `id` is the name of the file.
    ///
    /// # Errors
    ///
    /// The text is not a migration: an unknown key (with its line), a missing key, an unknown
    /// operation, a path that is refused (`CBK-0400`), or a `command` step (`CBK-0419`).
    pub fn parse(file: &str, text: &str, version: Version) -> Result<Self> {
        if let Ok(table) = text.parse::<toml::Table>()
            && let Some(toml::Value::Array(steps)) = table.get("step")
        {
            for (index, step) in steps.iter().enumerate() {
                let is_command = step
                    .get("op")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|op| op == "command");
                if is_command {
                    return Err(TemplateError::new(
                        codes::MIGRATION_COMMAND,
                        format!(
                            "migration `{file}` has a `command` step (step {}), which codebase refuses",
                            index + 1
                        ),
                        "a migration that runs a command would make an update run code from the policy repository on every machine; migrations are data (design/04 section 8)",
                        "replace it with `move`, `delete`, `toml_set`, `json_set`, `replace_regex` or `rename_project` steps",
                    )
                    .at(file, text, key_line(text, Some(index), "op")));
                }
            }
        }
        let raw: RawMigration = toml::from_str(text).map_err(|error| {
            let line = error
                .span()
                .map(|span| text.get(..span.start).unwrap_or("").matches('\n').count() + 1);
            invalid(
                file,
                text,
                line,
                format!("is not valid: {}", error.message()),
                "see design/04 section 8 for the keys of a migration and of its steps",
            )
        })?;
        let phase = match raw.phase.as_deref() {
            Some("before") => Phase::Before,
            Some("after") => Phase::After,
            Some(other) => {
                return Err(invalid(
                    file,
                    text,
                    key_line(text, None, "phase"),
                    format!("has the unknown phase `{other}`"),
                    "use `phase = \"before\"` or `phase = \"after\"`",
                ));
            }
            None => {
                return Err(invalid(
                    file,
                    text,
                    None,
                    "has no `phase`".to_owned(),
                    "add `phase = \"before\"` (on the working tree, before the merge) or `phase = \"after\"`",
                ));
            }
        };
        let from = match &raw.from {
            None => None,
            Some(text_of_from) => Some(Requirement::parse(text_of_from).map_err(|why| {
                invalid(
                    file,
                    text,
                    key_line(text, None, "from"),
                    format!("has a `from` that is not a requirement: {why}"),
                    "write comparators joined by commas, like `from = \">=1.0.0, <3.3.0\"`",
                )
            })?),
        };
        if raw.step.is_empty() {
            return Err(invalid(
                file,
                text,
                None,
                "has no `[[step]]`".to_owned(),
                "add at least one `[[step]]` with an `op`",
            ));
        }
        let mut steps = Vec::new();
        for (index, step) in raw.step.into_iter().enumerate() {
            steps.push(read_step(file, text, index, step)?);
        }
        Ok(Self {
            id: raw.id,
            version,
            from,
            phase,
            steps,
            file: file.to_owned(),
        })
    }
}

fn read_step(file: &str, text: &str, index: usize, raw: RawStep) -> Result<Step> {
    let number = index + 1;
    let op_line = key_line(text, Some(index), "op");
    let (allowed, required): (&[&str], &[&str]) = match raw.op.as_str() {
        "move" | "rename_project" => (&["from", "to"], &["from", "to"]),
        "delete" => (&["path"], &["path"]),
        "toml_set" | "json_set" => (&["file", "path", "value"], &["file", "path", "value"]),
        "replace_regex" => (
            &["file", "pattern", "replacement"],
            &["file", "pattern", "replacement"],
        ),
        other => {
            return Err(invalid(
                file,
                text,
                op_line,
                format!("has the unknown operation `{other}` in step {number}"),
                "use `move`, `delete`, `toml_set`, `json_set`, `replace_regex` or `rename_project`",
            ));
        }
    };
    let op = raw.op.as_str();
    let present = [
        ("from", raw.from.is_some()),
        ("to", raw.to.is_some()),
        ("path", raw.path.is_some()),
        ("file", raw.file.is_some()),
        ("value", raw.value.is_some()),
        ("pattern", raw.pattern.is_some()),
        ("replacement", raw.replacement.is_some()),
    ];
    for (key, here) in present {
        if here && !allowed.contains(&key) {
            return Err(invalid(
                file,
                text,
                key_line(text, Some(index), key),
                format!("has the key `{key}` in step {number}, which `{op}` does not take"),
                &format!("`{op}` takes {}", list(allowed)),
            ));
        }
        if !here && required.contains(&key) {
            return Err(invalid(
                file,
                text,
                op_line,
                format!("has a `{op}` step {number} without `{key}`"),
                &format!("`{op}` takes {}", list(allowed)),
            ));
        }
    }
    let path_at = |key: &str, value: &str| -> Result<()> {
        match path_problem(value) {
            None => Ok(()),
            Some(why) => Err(invalid(
                file,
                text,
                key_line(text, Some(index), key),
                format!("has the path `{value}` in step {number}, which {why}"),
                "paths are relative to the repository root, written with `/`, without `..`, and not under `.git/` or `.codebase/update/`",
            )),
        }
    };
    let text_of = |value: Option<String>| value.unwrap_or_default();
    match op {
        "move" | "rename_project" => {
            let from = text_of(raw.from);
            let to = text_of(raw.to);
            path_at("from", &from)?;
            path_at("to", &to)?;
            if from == to || to.starts_with(&format!("{from}/")) {
                return Err(invalid(
                    file,
                    text,
                    key_line(text, Some(index), "to"),
                    format!("moves `{from}` onto itself or into itself in step {number}"),
                    "name another destination",
                ));
            }
            if op == "move" {
                Ok(Step::Move { from, to })
            } else {
                Ok(Step::RenameProject { from, to })
            }
        }
        "delete" => {
            let path = text_of(raw.path);
            path_at("path", &path)?;
            Ok(Step::Delete { path })
        }
        "toml_set" | "json_set" => {
            let file_path = text_of(raw.file);
            let key = text_of(raw.path);
            path_at("file", &file_path)?;
            if let Some(why) = key_path_problem(&key) {
                return Err(invalid(
                    file,
                    text,
                    key_line(text, Some(index), "path"),
                    format!("has the key path `{key}` in step {number}, which {why}"),
                    "write the key path with dots, like `package.edition`",
                ));
            }
            let value = raw.value.unwrap_or(toml::Value::Boolean(false));
            if op == "json_set" && has_datetime(&value) {
                return Err(invalid(
                    file,
                    text,
                    key_line(text, Some(index), "value"),
                    format!("has a date as the `value` of a `json_set` in step {number}"),
                    "JSON has no dates; write the date as a string",
                ));
            }
            if op == "toml_set" {
                Ok(Step::TomlSet {
                    file: file_path,
                    path: key,
                    value,
                })
            } else {
                Ok(Step::JsonSet {
                    file: file_path,
                    path: key,
                    value,
                })
            }
        }
        _ => {
            let file_path = text_of(raw.file);
            let pattern = text_of(raw.pattern);
            path_at("file", &file_path)?;
            if let Err(error) = Regex::new(&pattern) {
                return Err(invalid(
                    file,
                    text,
                    key_line(text, Some(index), "pattern"),
                    format!(
                        "has a `pattern` in step {number} that is not a regular expression: {error}"
                    ),
                    "fix the expression (Rust regex syntax)",
                ));
            }
            Ok(Step::ReplaceRegex {
                file: file_path,
                pattern,
                replacement: text_of(raw.replacement),
            })
        }
    }
}

fn list(keys: &[&str]) -> String {
    keys.iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reads every migration of the layer `layer` from its tree (paths relative to the layer),
/// sorted by version then id.
///
/// The files are `migrations/v<X.Y.Z>/<id>.toml`; `migrations/README.md` is documentation.
pub(crate) fn load_all(layer: &str, tree: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Migration>> {
    let mut found = Vec::new();
    for (path, bytes) in tree {
        let Some(relative) = path.strip_prefix("migrations/") else {
            continue;
        };
        let wrong = |what: String, fix: &str| {
            TemplateError::new(
                codes::LAYER,
                format!("layer `{layer}`: `{path}` {what}"),
                "migrations are the files `migrations/v<X.Y.Z>/<id>.toml` (design/04 section 8)",
                fix,
            )
        };
        let Some((directory, name)) = relative.split_once('/') else {
            if relative == "README.md" {
                continue;
            }
            return Err(wrong(
                "is not a migration".to_owned(),
                "move it into `migrations/v<X.Y.Z>/`, or remove it",
            ));
        };
        let version = directory
            .strip_prefix('v')
            .and_then(Version::parse)
            .ok_or_else(|| {
                wrong(
                    format!("is in `{directory}`, which is not a version directory"),
                    "name the directory `v<X.Y.Z>`, like `v2.0.0`",
                )
            })?;
        let id = name
            .strip_suffix(".toml")
            .filter(|id| !id.is_empty() && !id.contains('/'))
            .ok_or_else(|| {
                wrong(
                    "is not `<id>.toml` directly under its version directory".to_owned(),
                    "name the file after the `id` of the migration, with `.toml`",
                )
            })?;
        let text = std::str::from_utf8(bytes)
            .map_err(|_| wrong("is not UTF-8".to_owned(), "save the migration as UTF-8"))?;
        let migration = Migration::parse(path, text, version)?;
        if migration.id != id {
            return Err(invalid(
                path,
                text,
                key_line(text, None, "id"),
                format!(
                    "has `id = \"{}\"`, which is not the name of its file (`{id}`)",
                    migration.id
                ),
                "make the `id` equal to the file name without `.toml`",
            ));
        }
        found.push(migration);
    }
    found.sort_by(|a, b| (a.version, &a.id).cmp(&(b.version, &b.id)));
    Ok(found)
}
