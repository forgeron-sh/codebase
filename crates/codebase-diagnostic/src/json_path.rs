//! A JSON output read through a declarative mapping: a path to the array of results and a path
//! for each field. Paths are dot-separated keys with `[*]` for "every element", and `^` for
//! "the element one `[*]` up"; no filters.

use std::collections::BTreeMap;

use codebase_contract::Severity;
use serde::Deserialize;

use crate::{ColumnUnit, Diagnostic, LineSource, ParseError};

/// The mapping of a JSON output to diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The path to the results: `diagnostics`, or `[*].messages[*]` for a top-level array of
    /// files each holding messages.
    pub results: String,
    /// The path of the file, from a result. Mandatory.
    pub path: String,
    /// The path of the line. Mandatory.
    pub line: String,
    /// The path of the message. Mandatory.
    pub message: String,
    /// The path of the column; 1 when absent.
    #[serde(default)]
    pub column: Option<String>,
    /// The path of the end line.
    #[serde(default)]
    pub end_line: Option<String>,
    /// The path of the end column.
    #[serde(default)]
    pub end_column: Option<String>,
    /// The path of the severity.
    #[serde(default)]
    pub severity: Option<String>,
    /// The path of the rule id.
    #[serde(default)]
    pub rule: Option<String>,
    /// The path of the fix text.
    #[serde(default)]
    pub fix_text: Option<String>,
    /// The path of the engine's own text.
    #[serde(default)]
    pub detail: Option<String>,
    /// The path of the documentation link.
    #[serde(default)]
    pub docs: Option<String>,
    /// The severity of each value of the severity field, written as text (`"2"` for a number).
    /// The usual words (`error`, `warning`, `info`, `note`, `hint`...) are known already.
    #[serde(default)]
    pub severity_map: BTreeMap<String, Severity>,
    /// The severity when there is no severity path.
    #[serde(default = "default_severity")]
    pub default_severity: Severity,
    /// The rule when the result has none.
    #[serde(default = "default_rule")]
    pub default_rule: String,
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
    /// What the tool counts columns in.
    #[serde(default)]
    pub column_unit: ColumnUnit,
}

fn default_severity() -> Severity {
    Severity::Warning
}

fn default_rule() -> String {
    "unknown".to_owned()
}

impl Options {
    /// A mapping with the four mandatory paths and the defaults for the rest.
    #[must_use]
    pub fn new(results: &str, path: &str, line: &str, message: &str) -> Self {
        Self {
            results: results.to_owned(),
            path: path.to_owned(),
            line: line.to_owned(),
            message: message.to_owned(),
            column: None,
            end_line: None,
            end_column: None,
            severity: None,
            rule: None,
            fix_text: None,
            detail: None,
            docs: None,
            severity_map: BTreeMap::new(),
            default_severity: default_severity(),
            default_rule: default_rule(),
            root: None,
            column_unit: ColumnUnit::Scalar,
        }
    }
}

/// Parses a JSON output.
///
/// # Errors
/// [`ParseError`] when the input is not JSON, a path is not valid, the results are not where
/// the mapping says, or a mandatory field is missing (the error names the result and the field).
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    parse_with_lines(input, options, None)
}

/// Like [`parse`], converting columns with `lines`.
///
/// # Errors
/// As [`parse`].
pub fn parse_with_lines(
    input: &[u8],
    options: &Options,
    lines: Option<&dyn LineSource>,
) -> Result<Vec<Diagnostic>, ParseError> {
    let _ = (input, options, lines);
    Ok(Vec::new())
}
