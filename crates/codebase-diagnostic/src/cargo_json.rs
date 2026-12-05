//! `cargo --message-format=json`: the `compiler-message` lines of rustc and clippy.

use codebase_contract::Severity;
use serde::Deserialize;
use serde_json::Value;

use crate::util::{checked, utf8};
use crate::{Diagnostic, Edit, ParseError, Position, Range};

const PARSER: &str = "cargo-json";

const DOCS_PREFIX: &str = "for further information visit ";

/// The options of the cargo JSON parser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
}

/// Parses the output of cargo, one JSON object per line; the lines that are not compiler
/// messages are ignored.
///
/// A compiler message becomes one diagnostic, at its primary span: the rule is the code
/// (`clippy::needless_return`, `unused_variables`, `E0425`, or `rustc` when there is none), the
/// fix text is the first `help` child, the docs link is the one clippy prints, `detail` is the
/// rendered text, and the suggestions marked `MachineApplicable` are the edits (the other
/// applicabilities are not). A message with no span, such as "1 warning emitted", is not a
/// diagnostic.
///
/// # Errors
/// [`ParseError`] naming the line that is not JSON or not a cargo message.
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    let text = utf8(PARSER, input)?;
    let mut out = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        if raw.trim().is_empty() {
            continue;
        }
        let at = Position::Line(index + 1);
        let fail = |message: String| ParseError::new(PARSER, at.clone(), message);
        let line: Value =
            serde_json::from_str(raw).map_err(|error| fail(format!("not JSON: {error}")))?;
        if line.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        let message = line
            .get("message")
            .filter(|message| message.is_object())
            .ok_or_else(|| fail("a compiler-message with no `message`".to_owned()))?;
        if let Some(diagnostic) = one(message, options).map_err(&fail)? {
            out.push(checked(PARSER, at.clone(), diagnostic)?);
        }
    }
    Ok(out)
}

fn severity(level: &str) -> Option<Severity> {
    match level {
        "error" | "error: internal compiler error" => Some(Severity::Error),
        "warning" => Some(Severity::Warning),
        "note" | "help" | "failure-note" => Some(Severity::Info),
        _ => None,
    }
}

fn number(span: &Value, key: &str) -> Result<u32, String> {
    span.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| format!("a span has no valid `{key}`"))
}

fn range_of(span: &Value) -> Result<Range, String> {
    Ok(
        Range::at(number(span, "line_start")?, number(span, "column_start")?)
            .to(number(span, "line_end")?, number(span, "column_end")?),
    )
}

fn path_of(span: &Value, options: &Options) -> Result<String, String> {
    let name = span
        .get("file_name")
        .and_then(Value::as_str)
        .ok_or("a span has no `file_name`")?;
    crate::paths::relative(name, options.root.as_deref())
}

/// The machine-applicable suggestions of a message and its children, in order.
fn edits(message: &Value, options: &Options, out: &mut Vec<Edit>) -> Result<(), String> {
    for span in message
        .get("spans")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let applicable = span.get("suggestion_applicability").and_then(Value::as_str)
            == Some("MachineApplicable");
        if let (true, Some(new_text)) = (
            applicable,
            span.get("suggested_replacement").and_then(Value::as_str),
        ) {
            out.push(Edit {
                path: path_of(span, options)?,
                range: range_of(span)?,
                new_text: new_text.to_owned(),
            });
        }
    }
    for child in message
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        edits(child, options, out)?;
    }
    Ok(())
}

fn one(message: &Value, options: &Options) -> Result<Option<Diagnostic>, String> {
    let level = message
        .get("level")
        .and_then(Value::as_str)
        .ok_or("a message with no `level`")?;
    let severity = severity(level).ok_or_else(|| format!("`{level}` is not a level of rustc"))?;
    let text = message
        .get("message")
        .and_then(Value::as_str)
        .ok_or("a message with no `message` text")?;
    let spans = message
        .get("spans")
        .and_then(Value::as_array)
        .ok_or("a message with no `spans`")?;
    let Some(primary) = spans
        .iter()
        .find(|span| span.get("is_primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| spans.first())
    else {
        return Ok(None);
    };
    let rule = message
        .pointer("/code/code")
        .and_then(Value::as_str)
        .unwrap_or("rustc");
    let mut diagnostic = Diagnostic::new(
        rule,
        severity,
        path_of(primary, options)?,
        range_of(primary)?,
        text,
    );
    diagnostic.detail = message
        .get("rendered")
        .and_then(Value::as_str)
        .map(str::to_owned);
    for child in message
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let is_help = child.get("level").and_then(Value::as_str) == Some("help");
        let Some(note) = child.get("message").and_then(Value::as_str) else {
            continue;
        };
        if !is_help {
            continue;
        }
        if let Some(url) = note.strip_prefix(DOCS_PREFIX) {
            diagnostic.docs.get_or_insert_with(|| url.trim().to_owned());
        } else if diagnostic.fix_text.is_none() {
            diagnostic.fix_text = Some(note.to_owned());
        }
    }
    edits(message, options, &mut diagnostic.edits)?;
    Ok(Some(diagnostic))
}
