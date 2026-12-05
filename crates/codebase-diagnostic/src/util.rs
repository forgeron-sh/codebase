//! Small helpers shared by the parsers.

use codebase_contract::Severity;

use crate::{Diagnostic, ParseError, Position};

/// The input as UTF-8 text, or an error at the offset of the first bad byte.
pub(crate) fn utf8<'a>(parser: &'static str, input: &'a [u8]) -> Result<&'a str, ParseError> {
    std::str::from_utf8(input).map_err(|error| {
        ParseError::new(
            parser,
            Position::Offset(error.valid_up_to()),
            "the input is not UTF-8",
        )
    })
}

/// The severity a word stands for: the words tools use for it, in any case.
pub(crate) fn severity_word(word: &str) -> Option<Severity> {
    match word.trim().to_ascii_lowercase().as_str() {
        "error" | "err" | "fatal" | "critical" | "blocker" | "major" | "high" => {
            Some(Severity::Error)
        }
        "warning" | "warn" | "minor" | "medium" => Some(Severity::Warning),
        "info" | "information" | "note" | "notice" | "hint" | "advice" | "help" | "suggestion"
        | "low" | "none" => Some(Severity::Info),
        _ => None,
    }
}

/// Checks a finished diagnostic; an invalid one is an error at `at`.
pub(crate) fn checked(
    parser: &'static str,
    at: Position,
    diagnostic: Diagnostic,
) -> Result<Diagnostic, ParseError> {
    match diagnostic.validate() {
        Ok(()) => Ok(diagnostic),
        Err(error) => Err(ParseError::new(parser, at, error.to_string())),
    }
}
