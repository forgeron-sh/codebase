//! Columns in the unit a tool counted them in, and their conversion to Unicode scalar values.
//!
//! A diagnostic never carries a byte offset or a UTF-16 position (DEC-0073). A tool that counts
//! in UTF-16 code units (ESLint, SARIF without `columnKind`) or in bytes is told so in the
//! options of its parser, and the parser converts when the caller gives it the lines.

use serde::{Deserialize, Serialize};

/// What a tool counts a column in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColumnUnit {
    /// Unicode scalar values (code points): what a diagnostic holds.
    #[default]
    Scalar,
    /// UTF-16 code units: ESLint, the SARIF default.
    Utf16,
    /// UTF-8 bytes.
    Utf8,
}

/// The text of a line of a file, so that a parser can convert a column. The crate reads no
/// file: the caller does, or gives a map.
pub trait LineSource {
    /// The 1-based `line` of `path` (relative, `/`), without its line ending, when known.
    fn line(&self, path: &str, line: u32) -> Option<String>;
}

impl<F: Fn(&str, u32) -> Option<String>> LineSource for F {
    fn line(&self, path: &str, line: u32) -> Option<String> {
        self(path, line)
    }
}

/// The 1-based column of `column` (in `unit`) counted in scalar values of `text`. `None` when
/// the column falls inside a character or past the end of the line plus one.
pub(crate) fn to_scalar(text: &str, column: u32, unit: ColumnUnit) -> Option<u32> {
    if unit == ColumnUnit::Scalar {
        return Some(column);
    }
    let target = usize::try_from(column.checked_sub(1)?).ok()?;
    let mut counted = 0_usize;
    let mut scalars = 0_u32;
    for c in text.chars() {
        if counted == target {
            return scalars.checked_add(1);
        }
        if counted > target {
            return None;
        }
        counted += match unit {
            ColumnUnit::Scalar => 1,
            ColumnUnit::Utf16 => c.len_utf16(),
            ColumnUnit::Utf8 => c.len_utf8(),
        };
        scalars = scalars.checked_add(1)?;
    }
    (counted == target)
        .then(|| scalars.checked_add(1))
        .flatten()
}

/// Converts the columns of a diagnostic position when a line source is given; otherwise the
/// columns are kept as they are (exact for lines that are ASCII).
pub(crate) struct Converter<'a> {
    pub(crate) unit: ColumnUnit,
    pub(crate) lines: Option<&'a dyn LineSource>,
}

impl Converter<'_> {
    /// `column` of `line` in `path`, in scalar values. `Err` says why not.
    pub(crate) fn column(&self, path: &str, line: u32, column: u32) -> Result<u32, String> {
        let Some(lines) = self.lines else {
            return Ok(column);
        };
        if self.unit == ColumnUnit::Scalar {
            return Ok(column);
        }
        let Some(text) = lines.line(path, line) else {
            return Err(format!(
                "no text for {path}:{line} to convert a {:?} column",
                self.unit
            ));
        };
        to_scalar(&text, column, self.unit).ok_or_else(|| {
            format!(
                "column {column} of {path}:{line} is not on a character boundary in {:?}",
                self.unit
            )
        })
    }
}
