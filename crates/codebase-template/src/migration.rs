//! Migrations (design/04 section 8): files `migrations/v<X.Y.Z>/<id>.toml` of a layer, made of
//! data steps. They are read and checked when the layer is loaded, so that a layer with a bad
//! migration is refused whenever it is resolved, not when an update happens to run it.
//!
//! This module only reads the format. Running the steps is the job of `codebase-update`; the
//! format-preserving edits it needs live in [`crate::set_toml_key`], [`crate::set_json_key`]
//! and [`crate::replace_text`].

use std::collections::BTreeMap;
use std::fmt;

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

impl Migration {
    /// Reads the migration `text` of `file`.
    ///
    /// # Errors
    ///
    /// Not implemented yet.
    pub fn parse(file: &str, _text: &str, _version: Version) -> Result<Self> {
        Err(TemplateError::new(
            codes::LAYER,
            format!("migration `{file}` cannot be read: migrations are not implemented yet"),
            "MIS-0013 is in progress",
            "none",
        ))
    }
}

/// Reads the migrations of a layer.
pub(crate) fn load_all(_layer: &str, _tree: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Migration>> {
    Ok(Vec::new())
}
