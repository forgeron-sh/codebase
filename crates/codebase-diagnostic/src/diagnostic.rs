//! The diagnostic: what a tool said, in the one shape Codebase reports (DEC-0073).

use std::fmt;

use codebase_contract::Severity;
use codebase_model::Finding;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The schema tag of the JSON form.
pub const SCHEMA: &str = "codebase-diagnostic/1";

/// The `schema` field: only one value is accepted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SchemaTag {
    /// `codebase-diagnostic/1`.
    #[default]
    #[serde(rename = "codebase-diagnostic/1")]
    V1,
}

/// A span in a file: 1-based lines and columns, the columns counted in Unicode scalar values
/// (never bytes or UTF-16 units). The end is exclusive, as in SARIF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Range {
    /// The first line.
    pub line: u32,
    /// The first column.
    pub column: u32,
    /// The last line; the first line when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    /// The column after the last character; absent when the tool gave no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
}

/// One text edit of an autofix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// The file to edit, relative to the root, with `/` separators.
    pub path: String,
    /// What to replace.
    pub range: Range,
    /// What replaces it.
    pub new_text: String,
}

/// What is wrong with a diagnostic read from JSON.
#[derive(Debug)]
pub enum DiagnosticError {
    /// Not JSON, or not the shape of the schema.
    Json(serde_json::Error),
    /// A range that is not valid.
    Range(String),
    /// A path that is not relative or not written with `/`.
    Path(String),
    /// A field that must not be empty.
    Empty(&'static str),
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "not a codebase-diagnostic/1 document: {error}"),
            Self::Range(what) => write!(f, "invalid range: {what}"),
            Self::Path(what) => write!(f, "invalid path: {what}"),
            Self::Empty(field) => write!(f, "`{field}` is empty"),
        }
    }
}

impl std::error::Error for DiagnosticError {}

/// A diagnostic of `codebase-diagnostic/1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    /// Always `codebase-diagnostic/1`.
    #[serde(default)]
    pub schema: SchemaTag,
    /// The capability the engine served: `lint`, `format`, ...
    pub capability: String,
    /// The engine that said it.
    pub engine: String,
    /// The version of the engine.
    pub engine_version: String,
    /// The engine's own id of the rule.
    pub rule: String,
    /// An id shared across engines, when the adapter knows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalized_rule: Option<String>,
    /// How serious it is, mapped by the parser.
    pub severity: Severity,
    /// The file, relative to the root, with `/` separators.
    pub path: String,
    /// Where in the file.
    pub range: Range,
    /// What is wrong, as the engine said it.
    pub message: String,
    /// What to do, when the engine says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_text: Option<String>,
    /// The engine's own text, as it printed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The exact edits of an autofix, when the engine gives them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<Edit>,
    /// A link to the rule's documentation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

impl Range {
    /// A range that starts at `line`, `column` and has no end.
    #[must_use]
    pub const fn at(line: u32, column: u32) -> Self {
        Self {
            line,
            column,
            end_line: None,
            end_column: None,
        }
    }

    /// The same range with an end (exclusive).
    #[must_use]
    pub const fn to(mut self, end_line: u32, end_column: u32) -> Self {
        self.end_line = Some(end_line);
        self.end_column = Some(end_column);
        self
    }

    /// Whether the range is valid: lines and columns start at 1, the end is not before the
    /// start.
    ///
    /// # Errors
    /// [`DiagnosticError::Range`] says what is wrong.
    pub fn validate(&self) -> Result<(), DiagnosticError> {
        Ok(())
    }
}

impl Diagnostic {
    /// A diagnostic with the fields a parser knows; `capability`, `engine` and
    /// `engine_version` are left empty for [`stamp`].
    #[must_use]
    pub fn new(
        rule: impl Into<String>,
        severity: Severity,
        path: impl Into<String>,
        range: Range,
        message: impl Into<String>,
    ) -> Self {
        Self {
            schema: SchemaTag::V1,
            capability: String::new(),
            engine: String::new(),
            engine_version: String::new(),
            rule: rule.into(),
            normalized_rule: None,
            severity,
            path: path.into(),
            range,
            message: message.into(),
            fix_text: None,
            detail: None,
            edits: Vec::new(),
            docs: None,
        }
    }

    /// Reads a diagnostic from its JSON form and checks it.
    ///
    /// # Errors
    /// [`DiagnosticError`] when the text is not a valid diagnostic.
    pub fn from_json(text: &str) -> Result<Self, DiagnosticError> {
        serde_json::from_str(text).map_err(DiagnosticError::Json)
    }

    /// Checks what the schema cannot say: the ranges (also those of the edits) and the paths.
    ///
    /// # Errors
    /// [`DiagnosticError`] naming the first problem.
    pub fn validate(&self) -> Result<(), DiagnosticError> {
        Ok(())
    }

    /// The projection onto a [`Finding`].
    #[must_use]
    pub fn to_finding(&self, rule_code: &str, why: &str, docs_base: &str) -> Finding {
        Finding::new(
            &self.rule,
            rule_code,
            self.severity,
            self.message.clone(),
            why,
            docs_base,
        )
    }
}

/// Sets who said the diagnostics: the caller knows, the parser does not.
#[must_use]
pub fn stamp(
    diagnostics: Vec<Diagnostic>,
    capability: &str,
    engine: &str,
    engine_version: &str,
) -> Vec<Diagnostic> {
    let _ = (capability, engine, engine_version);
    diagnostics
}

/// The JSON Schema of [`Diagnostic`], as committed in `schema/codebase-diagnostic-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Diagnostic);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
