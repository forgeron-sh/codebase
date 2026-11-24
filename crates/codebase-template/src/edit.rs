//! Setting one key of a TOML or JSON file without disturbing the rest of it (DEC-0048:
//! `toml_edit` and `jsonc-parser`). These are the editors of the `toml_set` and `json_set`
//! steps of a migration (MIS-0013). Both return `None` when the key already has the value, so
//! that a step applied to its own result changes nothing.

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;
use regex::Regex;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use crate::patch::{Json, from_node, to_input};

fn segments(path: &str) -> Result<Vec<&str>, String> {
    let keys: Vec<&str> = path.split('.').collect();
    if keys.iter().any(|key| key.is_empty()) {
        return Err(format!("`{path}` is not a dotted key path"));
    }
    Ok(keys)
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.value() == b.value(),
        (Value::Integer(a), Value::Integer(b)) => a.value() == b.value(),
        (Value::Float(a), Value::Float(b)) => a.value() == b.value(),
        (Value::Boolean(a), Value::Boolean(b)) => a.value() == b.value(),
        (Value::Datetime(a), Value::Datetime(b)) => a.value() == b.value(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| same_value(a, b))
        }
        (Value::InlineTable(a), Value::InlineTable(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same_value(value, other)))
        }
        _ => false,
    }
}

/// Sets `path` (a dotted key path) of the TOML document `text` to `value`, creating the
/// tables on the way. Comments, key order and layout stay as they are; the value takes the
/// place, spacing and trailing comment of the one it replaces.
///
/// # Errors
///
/// The text is not TOML, or the path goes through a key that is not a table (the message says
/// which).
pub fn toml_set(text: &str, path: &str, value: &Value) -> Result<Option<String>, String> {
    let keys = segments(path)?;
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error| format!("it is not valid TOML: {error}"))?;
    let has_content = !text.trim().is_empty();
    let Some((last, parents)) = keys.split_last() else {
        return Err("the key path is empty".to_owned());
    };
    let mut table: &mut dyn TableLike = document.as_table_mut();
    for key in parents {
        if !table.contains_key(key) {
            let mut created = Table::new();
            created.set_implicit(true);
            if has_content {
                created.decor_mut().set_prefix("\n");
            }
            table.insert(key, Item::Table(created));
        }
        table = table
            .get_mut(key)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| format!("`{key}` of `{path}` is not a table"))?;
    }
    let mut fresh = value.clone();
    fresh.decor_mut().clear();
    match table.get_mut(last) {
        Some(Item::Value(old)) => {
            if same_value(old, value) {
                return Ok(None);
            }
            *fresh.decor_mut() = old.decor().clone();
            *old = fresh;
        }
        Some(existing) => *existing = Item::Value(fresh),
        None => {
            table.insert(last, Item::Value(fresh));
        }
    }
    Ok(Some(document.to_string()))
}

fn json_of(value: &Value) -> Result<Json, String> {
    Ok(match value {
        Value::String(text) => Json::String(text.value().clone()),
        Value::Integer(number) => Json::Number(number.value().to_string()),
        Value::Float(number) if number.value().is_finite() => {
            Json::Number(number.value().to_string())
        }
        Value::Float(_) => return Err("a number that is not finite has no JSON form".to_owned()),
        Value::Boolean(flag) => Json::Bool(*flag.value()),
        Value::Datetime(_) => return Err("a date has no JSON form".to_owned()),
        Value::Array(array) => Json::Array(array.iter().map(json_of).collect::<Result<_, _>>()?),
        Value::InlineTable(table) => Json::Object(
            table
                .iter()
                .map(|(key, value)| Ok((key.to_owned(), json_of(value)?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

/// Sets `path` (a dotted key path) of the JSON document `text` to `value`, creating the
/// objects on the way. The rest of the file keeps its layout.
///
/// # Errors
///
/// The text is not a JSON object, the path goes through a key that is not an object, or the
/// value has no JSON form.
pub fn json_set(text: &str, path: &str, value: &Value) -> Result<Option<String>, String> {
    let keys = segments(path)?;
    let new = json_of(value)?;
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|error| format!("it is not valid JSON: {error}"))?;
    let mut object = root
        .object_value()
        .ok_or_else(|| "it is not a JSON object".to_owned())?;
    let Some((last, parents)) = keys.split_last() else {
        return Err("the key path is empty".to_owned());
    };
    for key in parents {
        object = object
            .object_value_or_create(key)
            .ok_or_else(|| format!("`{key}` of `{path}` is not an object"))?;
    }
    match object.get(last) {
        Some(property) => {
            if property
                .value()
                .and_then(|node| from_node(&node))
                .is_some_and(|old| old == new)
            {
                return Ok(None);
            }
            property.set_value(to_input(&new));
        }
        None => {
            object.append(last, to_input(&new));
        }
    }
    let mut out = root.to_string();
    if text.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(Some(out))
}

/// Replaces every match of `pattern` in `text` with `replacement` (`${name}` and `$1` name the
/// groups). `None` when nothing changes, which is also what a second run gives as long as the
/// pattern does not match its own replacement.
///
/// # Errors
///
/// `pattern` is not a regular expression.
pub fn replace_regex(
    text: &str,
    pattern: &str,
    replacement: &str,
) -> Result<Option<String>, String> {
    let regex = Regex::new(pattern)
        .map_err(|error| format!("`{pattern}` is not a regular expression: {error}"))?;
    let replaced = regex.replace_all(text, replacement);
    Ok(if replaced == text {
        None
    } else {
        Some(replaced.into_owned())
    })
}
