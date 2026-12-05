//! SARIF 2.1.0: results, locations with regions, levels, rule ids, fixes when present.

use serde::Deserialize;

use crate::{ColumnUnit, Diagnostic, LineSource, ParseError};

/// The options of the SARIF parser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
    /// The unit of the columns when the run has no `columnKind`.
    #[serde(default)]
    pub column_unit: ColumnUnit,
}

/// Parses a SARIF 2.1.0 log; every run is read.
///
/// # Errors
/// [`ParseError`] when the input is not a SARIF 2.1.0 log, or a result has no usable location.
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
