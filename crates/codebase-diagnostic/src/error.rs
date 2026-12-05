//! The error of a parser: what is wrong and where.

use std::fmt;

/// Where in the input a parser gave up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Position {
    /// A byte offset in the input.
    Offset(usize),
    /// A 1-based line of a text input.
    Line(usize),
    /// A 1-based line and column of a JSON text, as `serde_json` reports them.
    LineColumn(usize, usize),
    /// An item of a structured input, as a path: `runs[0].results[3]`.
    Item(String),
    /// The input as a whole, or an option.
    Input,
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offset(offset) => write!(f, "byte {offset}"),
            Self::Line(line) => write!(f, "line {line}"),
            Self::LineColumn(line, column) => write!(f, "line {line}, column {column}"),
            Self::Item(path) => f.write_str(path),
            Self::Input => f.write_str("input"),
        }
    }
}

/// A parser refused its input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The parser: `sarif`, `cargo-json`, `regex`, `json-path` or `unified-diff`.
    pub parser: &'static str,
    /// Where.
    pub at: Position,
    /// What is wrong.
    pub message: String,
}

impl ParseError {
    pub(crate) fn new(parser: &'static str, at: Position, message: impl Into<String>) -> Self {
        Self {
            parser,
            at,
            message: message.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.parser, self.at, self.message)
    }
}

impl std::error::Error for ParseError {}
