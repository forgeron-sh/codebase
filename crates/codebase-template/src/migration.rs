//! Migrations as data (design/04 section 8, MIS-0013): `migrations/v<X.Y.Z>/<id>.toml` of a
//! layer, made of data steps. They are read and checked when the layer is read, so a layer with
//! a migration that is wrong, that leaves the repository or that asks to run a command is
//! refused before any update starts. Running them is the job of `codebase-update`.

use std::fmt;

use regex::Regex;
use toml_edit::{Document, Item, Table, Value};

use crate::error::{Result, TemplateError, codes};

/// A version `X.Y.Z` of a layer or of a migration directory: three numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// `1.2.3` or `v1.2.3`. A pre-release or build part, a missing number or a leading zero is
    /// not a version.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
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
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Equal,
}

/// A requirement on a version: comparators `<`, `<=`, `>`, `>=`, `=` joined by `,`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    text: String,
    parts: Vec<(Comparator, Version)>,
}

impl Requirement {
    /// `>=1.0.0, <2.0.0`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = Vec::new();
        for part in text.split(',') {
            let part = part.trim();
            let (comparator, rest) = if let Some(rest) = part.strip_prefix("<=") {
                (Comparator::LessOrEqual, rest)
            } else if let Some(rest) = part.strip_prefix(">=") {
                (Comparator::GreaterOrEqual, rest)
            } else if let Some(rest) = part.strip_prefix('<') {
                (Comparator::Less, rest)
            } else if let Some(rest) = part.strip_prefix('>') {
                (Comparator::Greater, rest)
            } else if let Some(rest) = part.strip_prefix('=') {
                (Comparator::Equal, rest)
            } else {
                return None;
            };
            parts.push((comparator, Version::parse(rest.trim())?));
        }
        Some(Self {
            text: text.to_owned(),
            parts,
        })
    }

    /// Whether `version` satisfies every comparator.
    #[must_use]
    pub fn matches(&self, version: Version) -> bool {
        self.parts
            .iter()
            .all(|(comparator, bound)| match comparator {
                Comparator::Less => version < *bound,
                Comparator::LessOrEqual => version <= *bound,
                Comparator::Greater => version > *bound,
                Comparator::GreaterOrEqual => version >= *bound,
                Comparator::Equal => version == *bound,
            })
    }
}

impl fmt::Display for Requirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// When a migration runs: on the working tree before the merge, or on the merged result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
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

/// One data step of a migration.
#[derive(Clone, Debug)]
pub enum Step {
    /// A file or a directory.
    Move {
        from: String,
        to: String,
    },
    Delete {
        path: String,
    },
    TomlSet {
        file: String,
        path: String,
        value: Value,
    },
    JsonSet {
        file: String,
        path: String,
        value: Value,
    },
    ReplaceRegex {
        file: String,
        pattern: String,
        replacement: String,
    },
    RenameProject {
        from: String,
        to: String,
    },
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
#[derive(Clone, Debug)]
pub struct Migration {
    /// `migrations/v2.0.0/move-support.toml`, relative to the layer.
    pub file: String,
    /// The version of the directory it is in.
    pub version: Version,
    pub id: String,
    /// The old versions of the layer it applies to; every old version when absent.
    pub from: Option<Requirement>,
    pub phase: Phase,
    pub steps: Vec<Step>,
}

/// Where the text of a migration is, for the error that points into it.
struct Source<'a> {
    file: &'a str,
    text: &'a str,
}

impl Source<'_> {
    fn line(&self, offset: Option<usize>) -> Option<usize> {
        let before = self.text.get(..offset?)?;
        Some(before.matches('\n').count() + 1)
    }

    fn error(&self, offset: Option<usize>, what: String, fix: &str) -> TemplateError {
        TemplateError::new(
            codes::LAYER,
            format!("migration `{}` {what}", self.file),
            "a migration is data: `id`, `from`, `phase` and `[[step]]` tables of the six operations (design/04 section 8)",
            fix,
        )
        .at(self.file, self.text, self.line(offset))
    }
}

/// Why a path of a step is not acceptable: it must stay inside the repository and out of the
/// places Codebase and git keep their own state.
fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() {
        return Some("is empty".to_owned());
    }
    if path.contains('\\') || path.contains(':') || path.contains('\0') {
        return Some("is not a relative path written with `/`".to_owned());
    }
    if path.starts_with('/') {
        return Some("is absolute".to_owned());
    }
    let segments: Vec<&str> = path.split('/').collect();
    for segment in &segments {
        match *segment {
            "" => return Some("has an empty segment".to_owned()),
            "." => return Some("has a `.` segment".to_owned()),
            ".." => return Some("has a `..` segment".to_owned()),
            other if other.eq_ignore_ascii_case(".git") => {
                return Some("is under `.git/`".to_owned());
            }
            _ => {}
        }
    }
    if let [first, second, ..] = segments.as_slice()
        && first.eq_ignore_ascii_case(".codebase")
        && second.eq_ignore_ascii_case("update")
    {
        return Some("is under `.codebase/update/`".to_owned());
    }
    None
}

fn key_path_problem(path: &str) -> Option<&'static str> {
    if path.split('.').any(str::is_empty) {
        Some("is not a dotted key path (`a.b.c`)")
    } else {
        None
    }
}

const STEP_KEYS: &[(&str, &[&str])] = &[
    ("move", &["from", "to"]),
    ("delete", &["path"]),
    ("toml_set", &["file", "path", "value"]),
    ("json_set", &["file", "path", "value"]),
    ("replace_regex", &["file", "pattern", "replacement"]),
    ("rename_project", &["from", "to"]),
];

fn offset_of(table: &Table, key: &str) -> Option<usize> {
    table
        .get_key_value(key)
        .and_then(|(key, _)| key.span())
        .map(|span| span.start)
}

fn text_of(source: &Source<'_>, table: &Table, key: &str, context: &str) -> Result<String> {
    match table.get(key) {
        Some(Item::Value(Value::String(text))) => Ok(text.value().clone()),
        Some(item) => Err(source.error(
            offset_of(table, key).or_else(|| item.span().map(|span| span.start)),
            format!("has `{key}` {context} that is not a string"),
            "write it as a string",
        )),
        None => Err(source.error(
            table.span().map(|span| span.start),
            format!("is missing `{key}` {context}"),
            &format!("add `{key} = \"...\"`"),
        )),
    }
}

fn path_of(source: &Source<'_>, table: &Table, key: &str, context: &str) -> Result<String> {
    let path = text_of(source, table, key, context)?;
    if let Some(problem) = path_problem(&path) {
        return Err(source.error(
            offset_of(table, key),
            format!("has `{key} = \"{path}\"` {context}, which {problem}"),
            "a path is relative to the repository root, written with `/`, without `..`, and outside `.git/` and `.codebase/update/`",
        ));
    }
    Ok(path)
}

fn json_problem(value: &Value) -> Option<&'static str> {
    match value {
        Value::Datetime(_) => Some("a date has no JSON form"),
        Value::Float(float) if !float.value().is_finite() => Some("a number that is not finite"),
        Value::Array(array) => array.iter().find_map(json_problem),
        Value::InlineTable(table) => table.iter().find_map(|(_, value)| json_problem(value)),
        Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_) => None,
    }
}

fn step(source: &Source<'_>, table: &Table) -> Result<Step> {
    let op = text_of(source, table, "op", "of the step")?;
    if op == "command" {
        return Err(TemplateError::new(
            codes::COMMAND_STEP,
            format!(
                "migration `{}` has a `command` step, which this version of codebase refuses",
                source.file
            ),
            "a migration is data: running a command from a layer would make an update a way to run code from the policy repository on every machine (design/04 section 8)",
            "express the change with `move`, `delete`, `toml_set`, `json_set`, `replace_regex` or `rename_project`",
        )
        .at(source.file, source.text, source.line(offset_of(table, "op"))));
    }
    let Some((_, allowed)) = STEP_KEYS.iter().find(|(name, _)| *name == op) else {
        return Err(source.error(
            table.get("op").and_then(Item::span).map(|span| span.start),
            format!("has the unknown operation `{op}`"),
            "use `move`, `delete`, `toml_set`, `json_set`, `replace_regex` or `rename_project`",
        ));
    };
    for (key, _) in table.iter() {
        if key != "op" && !allowed.contains(&key) {
            return Err(source.error(
                offset_of(table, key),
                format!("has the unknown key `{key}` in a `{op}` step"),
                &format!("a `{op}` step has `op` and {}", quoted(allowed)),
            ));
        }
    }
    match op.as_str() {
        "move" => Ok(Step::Move {
            from: path_of(source, table, "from", "of a `move` step")?,
            to: path_of(source, table, "to", "of a `move` step")?,
        }),
        "delete" => Ok(Step::Delete {
            path: path_of(source, table, "path", "of a `delete` step")?,
        }),
        "rename_project" => Ok(Step::RenameProject {
            from: path_of(source, table, "from", "of a `rename_project` step")?,
            to: path_of(source, table, "to", "of a `rename_project` step")?,
        }),
        "replace_regex" => {
            let file = path_of(source, table, "file", "of a `replace_regex` step")?;
            let pattern = text_of(source, table, "pattern", "of a `replace_regex` step")?;
            let replacement = text_of(source, table, "replacement", "of a `replace_regex` step")?;
            if let Err(error) = Regex::new(&pattern) {
                return Err(source.error(
                    offset_of(table, "pattern"),
                    format!("has a `pattern` that is not a regular expression: {error}"),
                    "fix the expression (the `regex` crate syntax)",
                ));
            }
            Ok(Step::ReplaceRegex {
                file,
                pattern,
                replacement,
            })
        }
        _ => {
            let file = path_of(source, table, "file", &format!("of a `{op}` step"))?;
            let path = text_of(source, table, "path", &format!("of a `{op}` step"))?;
            if let Some(problem) = key_path_problem(&path) {
                return Err(source.error(
                    offset_of(table, "path"),
                    format!("has `path = \"{path}\"` that {problem}"),
                    "name the key like `agents.aliases`",
                ));
            }
            let value = match table.get("value") {
                Some(Item::Value(value)) => value.clone(),
                Some(_) => {
                    return Err(source.error(
                        offset_of(table, "value"),
                        "has a `value` that is a table".to_owned(),
                        "write the value inline: `value = { a = 1 }`",
                    ));
                }
                None => {
                    return Err(source.error(
                        table.span().map(|span| span.start),
                        format!("is missing `value` of a `{op}` step"),
                        "add `value = ...`",
                    ));
                }
            };
            if op == "json_set"
                && let Some(problem) = json_problem(&value)
            {
                return Err(source.error(
                    offset_of(table, "value"),
                    format!("has a `value` that cannot be JSON: {problem}"),
                    "use strings, numbers, booleans, arrays and inline tables",
                ));
            }
            Ok(if op == "toml_set" {
                Step::TomlSet { file, path, value }
            } else {
                Step::JsonSet { file, path, value }
            })
        }
    }
}

fn quoted(keys: &[&str]) -> String {
    keys.iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reads the migration `file` (`migrations/v<X.Y.Z>/<id>.toml`, relative to its layer).
///
/// # Errors
///
/// The text is not a migration: an unknown key (`CBK-0400`, with the line), a path that leaves
/// the repository or enters `.git/` or `.codebase/update/` (`CBK-0400`), an `id` that is not
/// the file name, a wrong `from`, `phase` or pattern, no step; a `command` step has its own
/// code (`CBK-0419`).
pub fn parse_migration(file: &str, text: &str) -> Result<Migration> {
    let source = Source { file, text };
    let located = file
        .strip_prefix("migrations/")
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(directory, name)| {
            let version = directory.strip_prefix('v').and_then(Version::parse)?;
            let id = name.strip_suffix(".toml")?;
            (!id.is_empty() && !id.contains('/')).then(|| (version, id.to_owned()))
        });
    let Some((version, expected)) = located else {
        return Err(source.error(
            None,
            "is not at `migrations/v<X.Y.Z>/<id>.toml`".to_owned(),
            "name the directory after the version it belongs to, like `migrations/v2.0.0/move-support.toml`",
        ));
    };
    let document = Document::parse(text).map_err(|error| {
        source.error(
            error.span().map(|span| span.start),
            format!("is not valid TOML: {}", error.message()),
            "see design/04 section 8 for the format",
        )
    })?;
    let root = document.as_table();
    for (key, _) in root.iter() {
        if !["id", "from", "phase", "step"].contains(&key) {
            return Err(source.error(
                offset_of(root, key),
                format!("has the unknown key `{key}`"),
                "a migration has `id`, `from`, `phase` and `[[step]]` tables",
            ));
        }
    }
    let id = text_of(&source, root, "id", "")?;
    if id != expected {
        return Err(source.error(
            offset_of(root, "id"),
            format!("has `id = \"{id}\"`, which is not its file name `{expected}`"),
            &format!("write `id = \"{expected}\"`, or rename the file"),
        ));
    }
    let from = match root.get("from") {
        None => None,
        Some(_) => {
            let requirement = text_of(&source, root, "from", "")?;
            Some(Requirement::parse(&requirement).ok_or_else(|| {
                source.error(
                    offset_of(root, "from"),
                    format!("has `from = \"{requirement}\"`, which is not a requirement"),
                    "write comparators `<`, `<=`, `>`, `>=` or `=` and a version, joined by `,`: `>=1.0.0, <2.0.0`",
                )
            })?)
        }
    };
    let phase = match text_of(&source, root, "phase", "")?.as_str() {
        "before" => Phase::Before,
        "after" => Phase::After,
        other => {
            return Err(source.error(
                offset_of(root, "phase"),
                format!("has `phase = \"{other}\"`"),
                "use `before` or `after`",
            ));
        }
    };
    let Some(tables) = root.get("step").and_then(Item::as_array_of_tables) else {
        return Err(source.error(
            None,
            "has no `[[step]]`".to_owned(),
            "add at least one `[[step]]` with an `op`",
        ));
    };
    let mut steps = Vec::new();
    for table in tables {
        steps.push(step(&source, table)?);
    }
    if steps.is_empty() {
        return Err(source.error(
            None,
            "has no `[[step]]`".to_owned(),
            "add at least one `[[step]]` with an `op`",
        ));
    }
    Ok(Migration {
        file: file.to_owned(),
        version,
        id,
        from,
        phase,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::{Requirement, Version, path_problem};

    #[test]
    fn versions_compare_as_numbers() {
        let ten = Version::parse("1.10.0");
        let two = Version::parse("1.2.0");
        assert!(ten > two);
        assert_eq!(
            Version::parse("v1.2.3").map(|v| v.to_string()),
            Some("1.2.3".to_owned())
        );
        for no in ["1.2", "1.2.3.4", "1.2.3-rc.1", "01.2.3", "", "v", "x.y.z"] {
            assert_eq!(Version::parse(no), None, "{no}");
        }
    }

    #[test]
    fn requirements() {
        let v = |text: &str| {
            Version::parse(text).unwrap_or(Version {
                major: 0,
                minor: 0,
                patch: 0,
            })
        };
        let range = Requirement::parse(">=1.0.0, <2.0.0");
        assert!(range.as_ref().is_some_and(|r| r.matches(v("1.5.0"))));
        assert!(range.as_ref().is_some_and(|r| !r.matches(v("2.0.0"))));
        assert!(range.as_ref().is_some_and(|r| r.matches(v("1.0.0"))));
        let exact = Requirement::parse("=1.0.0");
        assert!(exact.as_ref().is_some_and(|r| r.matches(v("1.0.0"))));
        assert!(exact.as_ref().is_some_and(|r| !r.matches(v("1.0.1"))));
        for no in ["", "1.0.0", "~1.0.0", "<", ">=1.0", "<1.0.0,"] {
            assert!(Requirement::parse(no).is_none(), "{no}");
        }
    }

    #[test]
    fn paths() {
        for ok in [
            "a",
            "a/b.txt",
            ".github/x.yml",
            ".gitignore",
            ".codebase/answers.toml",
        ] {
            assert_eq!(path_problem(ok), None, "{ok}");
        }
        for no in [
            "",
            "/a",
            "a/",
            "a//b",
            "./a",
            "a/../b",
            "..",
            ".git",
            ".GIT/config",
            "sub/.git/hooks",
            ".codebase/update",
            ".codebase/Update/x",
            "C:/a",
            "a\\b",
        ] {
            assert!(path_problem(no).is_some(), "{no}");
        }
    }
}
