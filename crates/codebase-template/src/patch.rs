//! Structured patches (design/04 section 4): a layer owns keys inside a native TOML or JSON
//! file. The file is edited, not regenerated, so that comments, key order and layout of the
//! other keys survive (DEC-0048: `toml_edit` for TOML, `jsonc-parser` for JSON).

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstObject, CstRootNode};
use toml_edit::{DocumentMut, Item, Table, Value as TomlValue};

use crate::error::{Result, TemplateError, codes};
use crate::layer::{Merge, PatchSpec, PatchTarget};

fn failure(file: &str, what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::PATCH,
        format!("cannot patch `{file}`: {what}"),
        "a patch edits the keys a layer owns and leaves the others as they are",
        fix,
    )
}

/// Applies the patch of `spec`: `patch` is the rendered file of the patching layer, `base` the
/// file as it is so far (`None` when no layer produced it before).
///
/// # Errors
///
/// A file is not valid TOML or JSON, the patch does not hold its key, or the key path crosses
/// something that is not a table or an object.
pub(crate) fn apply(
    file: &str,
    spec: &PatchSpec,
    base: Option<&str>,
    patch: &str,
) -> Result<String> {
    match &spec.target {
        PatchTarget::Toml(path) => toml(file, path, spec.merge, base, patch),
        PatchTarget::Json(path) => json(file, path, spec.merge, base, patch),
    }
}

fn segments(path: &str) -> Vec<&str> {
    path.split('.').filter(|part| !part.is_empty()).collect()
}

// ----- TOML -----

fn clear_positions(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(child) => clear_positions(child),
            Item::ArrayOfTables(array) => {
                for child in array.iter_mut() {
                    clear_positions(child);
                }
            }
            Item::Value(_) | Item::None => {}
        }
    }
}

fn separated(item: &mut Item, document_has_content: bool) {
    if let Item::Table(table) = item {
        clear_positions(table);
        let prefix = table
            .decor()
            .prefix()
            .and_then(|prefix| prefix.as_str())
            .unwrap_or("")
            .to_owned();
        if document_has_content && !prefix.starts_with('\n') {
            table.decor_mut().set_prefix(format!("\n{prefix}"));
        }
    }
}

fn same_value(a: &TomlValue, b: &TomlValue) -> bool {
    a.to_string().trim() == b.to_string().trim()
}

fn merge_item(target: &mut Table, key: &str, source: &Item, document_has_content: bool) {
    let Some(existing) = target.get_mut(key) else {
        let mut item = source.clone();
        separated(&mut item, document_has_content);
        target.insert(key, item);
        return;
    };
    match (existing, source) {
        (Item::Table(table), Item::Table(from)) => {
            for (child_key, child) in from.iter() {
                merge_item(table, child_key, child, document_has_content);
            }
        }
        (Item::Value(TomlValue::Array(array)), Item::Value(TomlValue::Array(from))) => {
            for element in from.iter() {
                if !array.iter().any(|known| same_value(known, element)) {
                    array.push(element.clone());
                }
            }
        }
        (Item::Value(old), Item::Value(new)) => {
            let decor = old.decor().clone();
            let mut value = new.clone();
            *value.decor_mut() = decor;
            *old = value;
        }
        (existing, from) => {
            let mut item = from.clone();
            separated(&mut item, document_has_content);
            *existing = item;
        }
    }
}

fn toml(file: &str, path: &str, merge: Merge, base: Option<&str>, patch: &str) -> Result<String> {
    let invalid = |which: &str, error: &dyn std::fmt::Display| {
        failure(
            file,
            format!("the {which} is not valid TOML: {error}"),
            "fix the file, or the template of the patching layer",
        )
    };
    let mut document: DocumentMut = base
        .unwrap_or("")
        .parse()
        .map_err(|error| invalid("file", &error))?;
    let patch_document: DocumentMut = patch.parse().map_err(|error| invalid("patch", &error))?;
    let keys = segments(path);
    let Some((last, parents)) = keys.split_last() else {
        return Err(failure(
            file,
            "the key path is empty".to_owned(),
            "name a key",
        ));
    };
    let mut source: &Item = patch_document.as_item();
    for key in &keys {
        source = source.get(key).ok_or_else(|| {
            failure(
                file,
                format!("the patch has no `{path}`"),
                "the rendered file of the patching layer holds the key it owns",
            )
        })?;
    }
    let has_content = !document.to_string().trim().is_empty();
    let mut table = document.as_table_mut();
    for key in parents {
        if !table.contains_key(key) {
            let mut implicit = Table::new();
            implicit.set_implicit(true);
            table.insert(key, Item::Table(implicit));
        }
        table = table
            .get_mut(key)
            .and_then(Item::as_table_mut)
            .ok_or_else(|| {
                failure(
                    file,
                    format!("`{key}` of `{path}` is not a table"),
                    "patch a key that is reached through tables",
                )
            })?;
    }
    match merge {
        Merge::Deep => merge_item(table, last, source, has_content),
        Merge::Replace => {
            let mut item = source.clone();
            let position = table
                .get(last)
                .and_then(Item::as_table)
                .and_then(Table::position);
            separated(&mut item, has_content && position.is_none());
            if let (Some(position), Item::Table(new)) = (position, &mut item) {
                new.set_position(Some(position));
            }
            table.insert(last, item);
        }
    }
    Ok(document.to_string())
}

// ----- JSON -----

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn from_node(node: &CstNode) -> Option<Json> {
    if let Some(object) = node.as_object() {
        let mut entries = Vec::new();
        for property in object.properties() {
            let name = property.decoded_name()?;
            entries.push((name, from_node(&property.value()?)?));
        }
        Some(Json::Object(entries))
    } else if let Some(array) = node.as_array() {
        let mut elements = Vec::new();
        for element in array.elements() {
            elements.push(from_node(&element)?);
        }
        Some(Json::Array(elements))
    } else if let Some(text) = node.as_string_lit() {
        text.decoded_value().ok().map(Json::String)
    } else if let Some(flag) = node.as_boolean_lit() {
        Some(Json::Bool(flag.value()))
    } else if node.as_null_keyword().is_some() {
        Some(Json::Null)
    } else {
        node.as_number_lit()
            .map(|number| Json::Number(number.to_string()))
    }
}

fn to_input(json: &Json) -> CstInputValue {
    match json {
        Json::Null => CstInputValue::Null,
        Json::Bool(value) => CstInputValue::Bool(*value),
        Json::Number(text) => CstInputValue::Number(text.clone()),
        Json::String(text) => CstInputValue::String(text.clone()),
        Json::Array(items) => CstInputValue::Array(items.iter().map(to_input).collect()),
        Json::Object(entries) => CstInputValue::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), to_input(value)))
                .collect(),
        ),
    }
}

fn merge_object(target: &CstObject, entries: &[(String, Json)]) {
    for (key, value) in entries {
        let Some(property) = target.get(key) else {
            target.append(key, to_input(value));
            continue;
        };
        match (value, property.value()) {
            (Json::Object(inner), Some(node)) if node.as_object().is_some() => {
                if let Some(object) = node.as_object() {
                    merge_object(&object, inner);
                }
            }
            (Json::Array(items), Some(node)) if node.as_array().is_some() => {
                if let Some(array) = node.as_array() {
                    let known: Vec<Json> = array.elements().iter().filter_map(from_node).collect();
                    for item in items {
                        if !known.contains(item) {
                            array.append(to_input(item));
                        }
                    }
                }
            }
            (replacement, Some(_) | None) => property.set_value(to_input(replacement)),
        }
    }
}

fn json(file: &str, path: &str, merge: Merge, base: Option<&str>, patch: &str) -> Result<String> {
    let options = ParseOptions::default();
    let invalid = |which: &str, error: &dyn std::fmt::Display| {
        failure(
            file,
            format!("the {which} is not valid JSON: {error}"),
            "fix the file, or the template of the patching layer",
        )
    };
    let patch_root =
        CstRootNode::parse(patch, &options).map_err(|error| invalid("patch", &error))?;
    let mut source = patch_root.value().as_ref().and_then(from_node);
    let keys = segments(path);
    let Some((last, parents)) = keys.split_last() else {
        return Err(failure(
            file,
            "the key path is empty".to_owned(),
            "name a key",
        ));
    };
    for key in &keys {
        source = match source {
            Some(Json::Object(entries)) => entries
                .into_iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            Some(_) | None => None,
        };
    }
    let source = source.ok_or_else(|| {
        failure(
            file,
            format!("the patch has no `{path}`"),
            "the rendered file of the patching layer holds the key it owns",
        )
    })?;
    let text = base.unwrap_or("");
    let root = CstRootNode::parse(text, &options).map_err(|error| invalid("file", &error))?;
    let mut object = root.object_value_or_create().ok_or_else(|| {
        failure(
            file,
            "the file is not a JSON object".to_owned(),
            "a JSON patch edits an object",
        )
    })?;
    for key in parents {
        object = object.object_value_or_create(key).ok_or_else(|| {
            failure(
                file,
                format!("`{key}` of `{path}` is not an object"),
                "patch a key that is reached through objects",
            )
        })?;
    }
    match merge {
        Merge::Deep => merge_object(&object, &[((*last).to_owned(), source)]),
        Merge::Replace => match object.get(last) {
            Some(property) => property.set_value(to_input(&source)),
            None => {
                object.append(last, to_input(&source));
            }
        },
    }
    let mut out = root.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}
