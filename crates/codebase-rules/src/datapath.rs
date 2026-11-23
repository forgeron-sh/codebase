//! `json_path` and `toml_path`: a value at a path of a JSON or TOML file.

use codebase_model::contract::Scalar;
use codebase_model::{Finding, Project, line_at};
use serde_json::Value;
use toml::de::{DeTable, DeValue};

use crate::Failure;
use crate::codes;
use crate::config::{Expect, PathSpec};
use crate::index::{Ctx, resolve};
use crate::meta::{Meta, Place};

/// What was found at the path.
enum Found {
    /// The file has no such value.
    Missing,
    /// The value, as text for the message, and whether it equals / matches.
    Value {
        shown: String,
        text: Option<String>,
        scalar: Option<Scalar>,
        line: Option<u32>,
    },
}

#[derive(Clone, Copy)]
pub(crate) enum Format {
    Json,
    Toml,
}

impl Format {
    fn code(self) -> &'static str {
        match self {
            Self::Json => codes::JSON_PATH,
            Self::Toml => codes::TOML_PATH,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Toml => "TOML",
        }
    }
}

pub(crate) fn run(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    spec: &PathSpec,
    format: Format,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    for project in projects {
        let path = resolve(&project.id, &spec.file);
        let place = |line| Place::file(Some(&project.id), &path, line);
        let Some(text) = ctx.read(&path)? else {
            out.push(meta.finding(
                format.code(),
                format!(
                    "`{path}` does not exist, so `{}` cannot be checked",
                    spec.path
                ),
                "this file must exist and hold the expected value",
                format!(
                    "create `{path}` with `{}` set as the rule expects",
                    spec.path
                ),
                place(None),
            ));
            continue;
        };
        let found = match format {
            Format::Json => look_json(&text, &spec.segments),
            Format::Toml => look_toml(&text, &spec.segments),
        };
        let found = match found {
            Ok(found) => found,
            Err(reason) => {
                out.push(meta.finding(
                    format.code(),
                    format!("`{path}` is not valid {}: {reason}", format.name()),
                    "a file the rules read must parse",
                    format!("fix the syntax of `{path}`"),
                    place(None),
                ));
                continue;
            }
        };
        if let Some((message, fix, line)) = problem(spec, &path, &found) {
            out.push(meta.finding(
                format.code(),
                message,
                "this value of the file is fixed by the rule",
                fix,
                place(line),
            ));
        }
    }
    Ok(())
}

/// What is wrong with the found value, if anything: message, fix, line.
fn problem(spec: &PathSpec, path: &str, found: &Found) -> Option<(String, String, Option<u32>)> {
    let name = &spec.path;
    match (&spec.expect, found) {
        (Expect::Exists(true), Found::Missing) => Some((
            format!("`{name}` is missing from `{path}`"),
            format!("add `{name}` to `{path}`"),
            None,
        )),
        (Expect::Exists(false), Found::Value { line, .. }) => Some((
            format!("`{path}` has `{name}`, which must not be there"),
            format!("remove `{name}` from `{path}`"),
            *line,
        )),
        (Expect::Exists(true) | Expect::Exists(false), _) => None,
        (Expect::Equals(want), Found::Missing) => Some((
            format!("`{name}` is missing from `{path}`, expected {}", show(want)),
            format!("set `{name}` to {} in `{path}`", show(want)),
            None,
        )),
        (
            Expect::Equals(want),
            Found::Value {
                shown,
                scalar,
                line,
                ..
            },
        ) => (scalar.as_ref() != Some(want)).then(|| {
            (
                format!("`{name}` is {shown} in `{path}`, expected {}", show(want)),
                format!("set `{name}` to {} in `{path}`", show(want)),
                *line,
            )
        }),
        (Expect::Matches(pattern), Found::Missing) => Some((
            format!(
                "`{name}` is missing from `{path}`, expected a value matching `{}`",
                pattern_text(pattern)
            ),
            format!(
                "set `{name}` in `{path}` to a value that matches `{}`",
                pattern_text(pattern)
            ),
            None,
        )),
        (
            Expect::Matches(pattern),
            Found::Value {
                shown, text, line, ..
            },
        ) => {
            let ok = text.as_deref().is_some_and(|text| pattern.is_match(text));
            (!ok).then(|| {
                (
                    format!(
                        "`{name}` is {shown} in `{path}`, which does not match `{}`",
                        pattern_text(pattern)
                    ),
                    format!(
                        "set `{name}` in `{path}` to a value that matches `{}`",
                        pattern_text(pattern)
                    ),
                    *line,
                )
            })
        }
    }
}

fn pattern_text(pattern: &regex::Regex) -> &str {
    let text = pattern.as_str();
    text.strip_prefix("\\A(?:")
        .and_then(|rest| rest.strip_suffix(")\\z"))
        .unwrap_or(text)
}

fn show(value: &Scalar) -> String {
    match value {
        Scalar::Bool(b) => format!("`{b}`"),
        Scalar::Integer(i) => format!("`{i}`"),
        Scalar::String(s) => format!("`\"{s}\"`"),
    }
}

fn look_json(text: &str, segments: &[String]) -> Result<Found, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut current = &root;
    for segment in segments {
        let next = match current {
            Value::Object(map) => map.get(segment),
            Value::Array(items) => segment.parse::<usize>().ok().and_then(|i| items.get(i)),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
        };
        match next {
            Some(next) => current = next,
            None => return Ok(Found::Missing),
        }
    }
    let (text_value, scalar) = match current {
        Value::String(s) => (Some(s.clone()), Some(Scalar::String(s.clone()))),
        Value::Bool(b) => (Some(b.to_string()), Some(Scalar::Bool(*b))),
        Value::Number(n) => (Some(n.to_string()), n.as_i64().map(Scalar::Integer)),
        Value::Null | Value::Array(_) | Value::Object(_) => (None, None),
    };
    Ok(Found::Value {
        shown: format!("`{current}`"),
        text: text_value,
        scalar,
        line: json_line(text, segments),
    })
}

/// The line of the last key of the path: the first `"key"` after the previous one. Exact for
/// the usual manifests; a repeated key name can point at the wrong place, never a missing one.
fn json_line(text: &str, segments: &[String]) -> Option<u32> {
    let mut from = 0;
    let mut last = None;
    for segment in segments {
        if segment.parse::<usize>().is_ok() {
            continue;
        }
        let needle = format!("\"{segment}\"");
        let rest = text.get(from..)?;
        let at = from + rest.find(&needle)?;
        last = Some(at);
        from = at + needle.len();
    }
    last.map(|at| line_at(text, at))
}

fn look_toml(text: &str, segments: &[String]) -> Result<Found, String> {
    let root = DeTable::parse(text).map_err(|error| error.message().to_owned())?;
    let mut table = Some(root.get_ref());
    let mut array: Option<&toml::de::DeArray<'_>> = None;
    let mut value: Option<&toml::Spanned<DeValue<'_>>> = None;
    let mut line = None;
    for segment in segments {
        let next = if let Some(table) = table {
            table
                .iter()
                .find(|(key, _)| key.get_ref().as_ref() == segment.as_str())
                .map(|(key, value)| (value, line_at(text, key.span().start)))
        } else if let Some(array) = array {
            segment
                .parse::<usize>()
                .ok()
                .and_then(|i| array.get(i))
                .map(|value| (value, line_at(text, value.span().start)))
        } else {
            None
        };
        let Some((next, at)) = next else {
            return Ok(Found::Missing);
        };
        line = Some(at);
        table = next.get_ref().as_table();
        array = next.get_ref().as_array();
        value = Some(next);
    }
    let Some(value) = value else {
        return Ok(Found::Missing);
    };
    let (shown, text_value, scalar) = match value.get_ref() {
        DeValue::String(s) => (
            format!("`\"{}\"`", s.as_ref()),
            Some(s.as_ref().to_owned()),
            Some(Scalar::String(s.as_ref().to_owned())),
        ),
        DeValue::Boolean(b) => (
            format!("`{b}`"),
            Some(b.to_string()),
            Some(Scalar::Bool(*b)),
        ),
        DeValue::Integer(i) => {
            let digits = i.as_str().replace('_', "");
            (
                format!("`{digits}`"),
                Some(digits.clone()),
                digits.parse::<i64>().ok().map(Scalar::Integer),
            )
        }
        DeValue::Float(_) | DeValue::Datetime(_) => ("a value".to_owned(), None, None),
        DeValue::Array(_) => ("an array".to_owned(), None, None),
        DeValue::Table(_) => ("a table".to_owned(), None, None),
    };
    Ok(Found::Value {
        shown,
        text: text_value,
        scalar,
        line,
    })
}
