//! A JSON output read through a declarative mapping: a path to the array of results and a path
//! for each field. Paths are dot-separated keys with `[*]` for "every element", and `^` for
//! "the element one `[*]` up"; no filters.

use std::collections::BTreeMap;

use codebase_contract::Severity;
use serde::Deserialize;
use serde_json::Value;

use crate::columns::Converter;
use crate::util::{checked, severity_word};
use crate::{ColumnUnit, Diagnostic, LineSource, ParseError, Position, Range};

const PARSER: &str = "json-path";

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

/// One step of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// `name`: the member of an object.
    Key(String),
    /// `[*]`: every element of an array.
    All,
    /// `^`: the element one `[*]` up (field paths only).
    Up,
}

fn option_error(message: String) -> ParseError {
    ParseError::new(PARSER, Position::Input, message)
}

/// The steps of `path`; `allow_up` for a field path.
fn steps(what: &str, path: &str, allow_up: bool) -> Result<Vec<Step>, ParseError> {
    let bad = |why: &str| {
        option_error(format!(
            "{what} `{path}`: {why} (dots, names, `[*]` and a leading `^` only)"
        ))
    };
    if path.is_empty() {
        return Err(bad("empty path"));
    }
    let mut out = Vec::new();
    for token in path.split('.') {
        if token == "^" {
            if !allow_up || out.iter().any(|step| *step != Step::Up) {
                return Err(bad("`^` is only allowed first in a field path"));
            }
            out.push(Step::Up);
            continue;
        }
        let (name, all) = match token.strip_suffix("[*]") {
            Some(name) => (name, true),
            None => (token, false),
        };
        if name.is_empty() && !all {
            return Err(bad("an empty step"));
        }
        if name.contains(['[', ']', '*', '?', '(', ')', '@', '^', '$', '\'', '"']) {
            return Err(bad("a name with a filter or an index"));
        }
        if !name.is_empty() {
            out.push(Step::Key(name.to_owned()));
        }
        if all {
            out.push(Step::All);
        }
    }
    Ok(out)
}

/// A result, the elements of the arrays on the way to it (the last is the result itself) and
/// their indexes.
struct Found<'a> {
    frames: Vec<&'a Value>,
    indexes: Vec<usize>,
}

fn collect<'a>(
    value: &'a Value,
    steps: &[Step],
    found: &mut Found<'a>,
    out: &mut Vec<(&'a Value, Vec<&'a Value>, Vec<usize>)>,
    label: &str,
) -> Result<(), ParseError> {
    let at = || Position::Item(label.to_owned());
    match steps.split_first() {
        None => {
            let Value::Array(items) = value else {
                return Err(ParseError::new(
                    PARSER,
                    at(),
                    "the results are not an array",
                ));
            };
            for (index, item) in items.iter().enumerate() {
                found.frames.push(item);
                found.indexes.push(index);
                out.push((item, found.frames.clone(), found.indexes.clone()));
                found.frames.pop();
                found.indexes.pop();
            }
            Ok(())
        }
        Some((Step::Key(key), rest)) => {
            let Some(next) = value.get(key) else {
                return Err(ParseError::new(
                    PARSER,
                    at(),
                    format!("no `{key}` where the results should be (results path `{label}`)"),
                ));
            };
            collect(next, rest, found, out, label)
        }
        Some((Step::All, rest)) => {
            let Value::Array(items) = value else {
                return Err(ParseError::new(
                    PARSER,
                    at(),
                    format!("expected an array for `[*]` in the results path `{label}`"),
                ));
            };
            for (index, item) in items.iter().enumerate() {
                found.frames.push(item);
                found.indexes.push(index);
                if rest.is_empty() {
                    out.push((item, found.frames.clone(), found.indexes.clone()));
                } else {
                    collect(item, rest, found, out, label)?;
                }
                found.frames.pop();
                found.indexes.pop();
            }
            Ok(())
        }
        Some((Step::Up, _)) => Err(ParseError::new(PARSER, at(), "`^` in the results path")),
    }
}

/// `path` as written for result number `indexes` (`items[1]`).
fn name_of(results: &[Step], indexes: &[usize]) -> String {
    let mut out = String::new();
    let mut taken = indexes.iter();
    for step in results {
        match step {
            Step::Key(key) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            Step::All => {
                if let Some(index) = taken.next() {
                    out.push_str(&format!("[{index}]"));
                }
            }
            Step::Up => {}
        }
    }
    if let Some(index) = taken.next() {
        out.push_str(&format!("[{index}]"));
    }
    out
}

/// The value of a field path, from a result and the elements above it.
fn resolve<'a>(path: &[Step], frames: &[&'a Value]) -> Option<&'a Value> {
    let ups = path.iter().take_while(|step| **step == Step::Up).count();
    let start = frames.len().checked_sub(1)?.checked_sub(ups)?;
    let mut current: &Value = frames.get(start)?;
    for step in path.iter().skip(ups) {
        current = match step {
            Step::Key(key) => current.get(key)?,
            Step::All => current.as_array()?.first()?,
            Step::Up => return None,
        };
    }
    (!current.is_null()).then_some(current)
}

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

fn unsigned(value: &Value) -> Option<u32> {
    match value {
        Value::Number(number) => number.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(text) => text.trim().parse().ok(),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => None,
    }
}

/// A compiled mapping.
struct Mapping {
    results: Vec<Step>,
    path: Vec<Step>,
    line: Vec<Step>,
    message: Vec<Step>,
    column: Option<Vec<Step>>,
    end_line: Option<Vec<Step>>,
    end_column: Option<Vec<Step>>,
    severity: Option<Vec<Step>>,
    rule: Option<Vec<Step>>,
    fix_text: Option<Vec<Step>>,
    detail: Option<Vec<Step>>,
    docs: Option<Vec<Step>>,
}

fn optional(what: &str, path: Option<&String>) -> Result<Option<Vec<Step>>, ParseError> {
    path.map(|path| steps(what, path, true)).transpose()
}

fn compile(options: &Options) -> Result<Mapping, ParseError> {
    Ok(Mapping {
        results: steps("the results path", &options.results, false)?,
        path: steps("the path field", &options.path, true)?,
        line: steps("the line field", &options.line, true)?,
        message: steps("the message field", &options.message, true)?,
        column: optional("the column field", options.column.as_ref())?,
        end_line: optional("the end_line field", options.end_line.as_ref())?,
        end_column: optional("the end_column field", options.end_column.as_ref())?,
        severity: optional("the severity field", options.severity.as_ref())?,
        rule: optional("the rule field", options.rule.as_ref())?,
        fix_text: optional("the fix_text field", options.fix_text.as_ref())?,
        detail: optional("the detail field", options.detail.as_ref())?,
        docs: optional("the docs field", options.docs.as_ref())?,
    })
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
    let mapping = compile(options)?;
    let document: Value = serde_json::from_slice(input).map_err(|error| {
        ParseError::new(
            PARSER,
            Position::LineColumn(error.line(), error.column()),
            error.to_string(),
        )
    })?;
    let mut found = Found {
        frames: vec![&document],
        indexes: Vec::new(),
    };
    let mut results = Vec::new();
    collect(
        &document,
        &mapping.results,
        &mut found,
        &mut results,
        &options.results,
    )?;
    let converter = Converter {
        unit: options.column_unit,
        lines,
    };
    let mut out = Vec::with_capacity(results.len());
    for (_, frames, indexes) in results {
        let at = Position::Item(name_of(&mapping.results, &indexes));
        let fail = |message: String| ParseError::new(PARSER, at.clone(), message);
        let mandatory = |name: &str, path: &[Step], written: &str| {
            resolve(path, &frames).ok_or_else(|| {
                fail(format!(
                    "mandatory field `{name}` is missing (path `{written}`)"
                ))
            })
        };
        let number = |name: &str, value: &Value| {
            unsigned(value).ok_or_else(|| fail(format!("field `{name}` is not a number")))
        };
        let string = |name: &str, value: &Value| {
            text(value).ok_or_else(|| fail(format!("field `{name}` is not text")))
        };
        let raw_path = string("path", mandatory("path", &mapping.path, &options.path)?)?;
        let path = crate::paths::relative(&raw_path, options.root.as_deref()).map_err(&fail)?;
        let line = number("line", mandatory("line", &mapping.line, &options.line)?)?;
        let message = string(
            "message",
            mandatory("message", &mapping.message, &options.message)?,
        )?;
        let optional_number = |name: &str, field: Option<&Vec<Step>>| {
            field
                .and_then(|field| resolve(field, &frames))
                .map(|value| number(name, value))
                .transpose()
        };
        let optional_text = |field: Option<&Vec<Step>>| {
            field
                .and_then(|field| resolve(field, &frames))
                .and_then(text)
        };
        let column = optional_number("column", mapping.column.as_ref())?.unwrap_or(1);
        let end_line = optional_number("end_line", mapping.end_line.as_ref())?;
        let end_column = optional_number("end_column", mapping.end_column.as_ref())?;
        let mut range = Range::at(line, converter.column(&path, line, column).map_err(&fail)?);
        range.end_line = end_line;
        range.end_column = end_column
            .map(|end| converter.column(&path, end_line.unwrap_or(line), end))
            .transpose()
            .map_err(&fail)?;
        let severity = match optional_text(mapping.severity.as_ref()) {
            None => options.default_severity,
            Some(word) => options
                .severity_map
                .get(&word)
                .copied()
                .or_else(|| severity_word(&word))
                .ok_or_else(|| {
                    fail(format!(
                        "`{word}` is not a severity I know: add it to `severity_map`"
                    ))
                })?,
        };
        let rule =
            optional_text(mapping.rule.as_ref()).unwrap_or_else(|| options.default_rule.clone());
        let mut diagnostic = Diagnostic::new(rule, severity, path, range, message);
        diagnostic.fix_text = optional_text(mapping.fix_text.as_ref());
        diagnostic.detail = optional_text(mapping.detail.as_ref());
        diagnostic.docs = optional_text(mapping.docs.as_ref());
        out.push(checked(PARSER, at.clone(), diagnostic)?);
    }
    Ok(out)
}
