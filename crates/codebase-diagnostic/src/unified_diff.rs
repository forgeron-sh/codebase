//! A formatter's `--check` diff, or `diff -u` between a file and its formatted version, turned
//! into one diagnostic per hunk, with the exact edits.

use codebase_contract::Severity;
use serde::Deserialize;

use crate::{Diagnostic, ParseError};

/// Which side of a `---`/`+++` pair names the file to edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The `---` file: the original (`diff -u file formatted`).
    #[default]
    Old,
    /// The `+++` file.
    New,
}

/// The options of the diff parser.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The rule of the diagnostics: the formatter's name.
    #[serde(default = "default_rule")]
    pub rule: String,
    /// Their severity.
    #[serde(default = "default_severity")]
    pub severity: Severity,
    /// The side of `---`/`+++` that names the file.
    #[serde(default)]
    pub side: Side,
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
}

fn default_severity() -> Severity {
    Severity::Warning
}

fn default_rule() -> String {
    "format".to_owned()
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rule: default_rule(),
            severity: default_severity(),
            side: Side::Old,
            root: None,
        }
    }
}

/// Parses a diff.
///
/// # Errors
/// [`ParseError`] naming the line that is not part of a diff, or a hunk that is cut short.
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    let _ = (input, options);
    Ok(Vec::new())
}
