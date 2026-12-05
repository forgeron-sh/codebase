//! Line-oriented text: `file:line:col: severity: message`, read with one regex with named
//! groups.

use codebase_contract::Severity;
use regex::{Captures, Regex};
use serde::Deserialize;

use crate::columns::Converter;
use crate::util::{checked, severity_word, utf8};
use crate::{ColumnUnit, Diagnostic, LineSource, ParseError, Position, Range};

const PARSER: &str = "regex";

/// The options of the regex parser.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The regex, matched against each line. Named groups: `path`, `line` and `message` are
    /// required; `column`, `end_line`, `end_column`, `severity` and `rule` are optional.
    pub pattern: String,
    /// The severity when there is no `severity` group.
    #[serde(default = "default_severity")]
    pub severity: Severity,
    /// The rule when there is no `rule` group.
    #[serde(default = "default_rule")]
    pub rule: String,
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
    /// Options for `pattern` with the defaults.
    #[must_use]
    pub fn new(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            severity: default_severity(),
            rule: default_rule(),
            root: None,
            column_unit: ColumnUnit::Scalar,
        }
    }
}

/// The result of [`parse_counted`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// The diagnostics, in the order of the lines.
    pub diagnostics: Vec<Diagnostic>,
    /// The non-empty lines that did not match, ignored.
    pub ignored: usize,
}

/// Parses `input`, ignoring the lines that do not match.
///
/// # Errors
/// [`ParseError`] when the input is not UTF-8, the pattern is not valid or lacks a required
/// group, or a matched line holds a value that cannot be read.
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    parse_counted(input, options, None).map(|parsed| parsed.diagnostics)
}

/// Like [`parse`], also counting the ignored lines, and converting columns with `lines`.
///
/// # Errors
/// As [`parse`].
pub fn parse_counted(
    input: &[u8],
    options: &Options,
    lines: Option<&dyn LineSource>,
) -> Result<Parsed, ParseError> {
    let text = utf8(PARSER, input)?;
    let option_error = |message: String| ParseError::new(PARSER, Position::Input, message);
    let regex = Regex::new(&options.pattern)
        .map_err(|error| option_error(format!("the pattern is not a regex: {error}")))?;
    for group in ["path", "line", "message"] {
        if !regex.capture_names().flatten().any(|name| name == group) {
            return Err(option_error(format!(
                "the pattern has no group named `{group}`"
            )));
        }
    }
    let converter = Converter {
        unit: options.column_unit,
        lines,
    };
    let mut parsed = Parsed {
        diagnostics: Vec::new(),
        ignored: 0,
    };
    for (index, raw) in text.lines().enumerate() {
        if raw.trim().is_empty() {
            continue;
        }
        let Some(captures) = regex.captures(raw) else {
            parsed.ignored += 1;
            continue;
        };
        let at = Position::Line(index + 1);
        let diagnostic = read(&captures, raw, options, &converter)
            .map_err(|message| ParseError::new(PARSER, at.clone(), message))?;
        parsed.diagnostics.push(checked(PARSER, at, diagnostic)?);
    }
    Ok(parsed)
}

fn number(captures: &Captures<'_>, group: &str) -> Result<Option<u32>, String> {
    let Some(found) = captures.name(group) else {
        return Ok(None);
    };
    found
        .as_str()
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("`{}` is not a valid {group}", found.as_str()))
}

fn read(
    captures: &Captures<'_>,
    raw: &str,
    options: &Options,
    converter: &Converter<'_>,
) -> Result<Diagnostic, String> {
    let group = |name: &str| captures.name(name).map(|found| found.as_str());
    let path = crate::paths::relative(group("path").unwrap_or_default(), options.root.as_deref())?;
    let line = number(captures, "line")?.ok_or("the line group did not match")?;
    let column = number(captures, "column")?.unwrap_or(1);
    let severity = match group("severity") {
        Some(word) => severity_word(word).ok_or_else(|| {
            format!("`{word}` is not a severity I know (error, warning, info...)")
        })?,
        None => options.severity,
    };
    let mut range = Range::at(line, converter.column(&path, line, column)?);
    let end_line = number(captures, "end_line")?;
    let end_column = number(captures, "end_column")?;
    if end_line.is_some() || end_column.is_some() {
        let at_line = end_line.unwrap_or(line);
        range.end_line = end_line;
        range.end_column = end_column
            .map(|end| converter.column(&path, at_line, end))
            .transpose()?;
    }
    let rule = group("rule").unwrap_or(&options.rule);
    let message = group("message").unwrap_or_default().trim();
    let mut diagnostic = Diagnostic::new(rule, severity, path, range, message);
    diagnostic.detail = Some(raw.to_owned());
    Ok(diagnostic)
}
