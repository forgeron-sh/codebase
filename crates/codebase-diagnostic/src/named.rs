//! The parsers by the name an engine adapter gives them (`parse = "sarif"`), with the options
//! the adapter writes (`parse_options`, text only) and the ones the runner adds (MIS-0098).
//! `root` is the repository root, so that an absolute path becomes relative; `fallback_path` is
//! where a SARIF result with no file is read.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{
    Diagnostic, ParseError, Position, cargo_json, json_path, regex_lines, sarif, unified_diff,
};

/// What the runner knows and the adapter does not.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context<'a> {
    /// The repository root, stripped from absolute paths.
    pub root: Option<&'a str>,
    /// Where a SARIF result with no file is read, when the adapter names none.
    pub fallback_path: Option<&'a str>,
}

fn problem(parser: &'static str, message: impl Into<String>) -> ParseError {
    ParseError::new(parser, Position::Input, message)
}

/// The parser of that name, as a static name.
fn known(parser: &str) -> Option<&'static str> {
    ["sarif", "cargo-json", "regex", "json-path", "unified-diff"]
        .into_iter()
        .find(|name| *name == parser)
}

fn object(parser: &str, options: &BTreeMap<String, String>, context: &Context<'_>) -> Value {
    let mut map = Map::new();
    for (name, value) in options {
        // The adapter writes `items` for what the parser calls `results`.
        let name = if parser == "json-path" && name == "items" {
            "results"
        } else {
            name
        };
        map.insert(name.to_owned(), Value::String(value.clone()));
    }
    if let Some(root) = context.root
        && !map.contains_key("root")
    {
        map.insert("root".to_owned(), Value::String(root.to_owned()));
    }
    if parser == "sarif"
        && let Some(fallback) = context.fallback_path
        && !map.contains_key("fallback_path")
    {
        map.insert(
            "fallback_path".to_owned(),
            Value::String(fallback.to_owned()),
        );
    }
    Value::Object(map)
}

fn options_of<T: DeserializeOwned>(parser: &'static str, value: Value) -> Result<T, ParseError> {
    serde_json::from_value(value).map_err(|error| {
        problem(
            parser,
            format!("the options of the parser are not valid: {error}"),
        )
    })
}

/// Parses `input` with the parser `parser`.
///
/// # Errors
/// [`ParseError`] when the parser is unknown, its options are not valid, or the input is not
/// what the parser reads.
pub fn parse(
    parser: &str,
    options: &BTreeMap<String, String>,
    context: &Context<'_>,
    input: &[u8],
) -> Result<Vec<Diagnostic>, ParseError> {
    let Some(name) = known(parser) else {
        return Err(problem("unknown", format!("`{parser}` is not a parser")));
    };
    let value = object(name, options, context);
    match name {
        "sarif" => sarif::parse(input, &options_of(name, value)?),
        "cargo-json" => cargo_json::parse(input, &options_of(name, value)?),
        "regex" => regex_lines::parse(input, &options_of(name, value)?),
        "json-path" => json_path::parse(input, &options_of(name, value)?),
        _ => unified_diff::parse(input, &options_of(name, value)?),
    }
}

/// The problem with the options of `parser`, found without any input: a pattern that is not a
/// regex or lacks a required group, an option the parser does not read.
#[must_use]
pub fn check_options(parser: &str, options: &BTreeMap<String, String>) -> Option<String> {
    if parser == "regex" {
        let pattern = options.get("pattern")?;
        return match regex::Regex::new(pattern) {
            Err(error) => Some(format!("the pattern is not a regex: {error}")),
            Ok(regex) => ["path", "line", "message"].iter().find_map(|group| {
                (!regex.capture_names().flatten().any(|name| name == *group))
                    .then(|| format!("the pattern has no group named `{group}`"))
            }),
        };
    }
    None
}
