//! Structured patches (design/04 section 4): a layer owns keys inside a native TOML or JSON
//! file. The file is edited, not regenerated, so that comments, key order and layout of the
//! other keys survive (DEC-0048: `toml_edit` for TOML, `jsonc-parser` for JSON).

use std::collections::{BTreeMap, BTreeSet};

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstObject, CstRootNode};
use toml_edit::{Decor, DocumentMut, Item, Table, Value as TomlValue};

use crate::error::{Result, TemplateError, codes};
use crate::layer::{Merge, PatchFormat, PatchSpec, PatchTarget};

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

// ----- The three-way merge of the patched keys (design/04 section 5.2, MIS-0011) -----

/// A key that both sides changed to different values. `None` is a key that is absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyConflict {
    /// The dotted path of the key.
    pub key: String,
    /// The value in the working tree.
    pub yours: Option<String>,
    /// The value the new layers set.
    pub theirs: Option<String>,
}

/// The result of [`merge_keys`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMerge {
    /// The file with the keys merged; the other lines are the working tree's, byte for byte.
    pub text: String,
    /// The keys changed on both sides.
    pub conflicts: Vec<KeyConflict>,
    /// The keys the new layers no longer patch and that were edited locally, and the tables the
    /// owner wrote under a patched key that the layers would write otherwise: they stay.
    pub kept: Vec<String>,
    /// The tables under a patched key that are the owner's after this merge (MIS-0047): those
    /// of `kept` that the owner wrote, and those recorded as the owner's that are still there.
    /// The caller records them, and gives them back to the next merge of the file.
    pub owned: Vec<String>,
}

/// One format of file, as far as the key merge needs it.
trait Document: Sized {
    type Leaf: Clone;
    fn parse(file: &str, text: &str) -> Result<Self>;
    /// The values at or under `key` (a table or an object is walked, anything else is a value).
    fn leaves(&self, key: &[String]) -> BTreeMap<Vec<String>, Self::Leaf>;
    fn same(a: &Self::Leaf, b: &Self::Leaf) -> bool;
    fn show(leaf: &Self::Leaf) -> String;
    fn set(&mut self, file: &str, path: &[String], leaf: &Self::Leaf) -> Result<()>;
    fn remove(&mut self, file: &str, path: &[String]) -> Result<()>;
    fn print(&self) -> String;
}

fn same_option<D: Document>(a: Option<&D::Leaf>, b: Option<&D::Leaf>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => D::same(a, b),
        (Some(_), None) | (None, Some(_)) => false,
    }
}

fn apply_change<D: Document>(
    document: &mut D,
    file: &str,
    path: &[String],
    leaf: Option<&D::Leaf>,
) -> Result<()> {
    match leaf {
        Some(leaf) => document.set(file, path, leaf),
        None => document.remove(file, path),
    }
}

/// The tables directly under the patched `key` that the owner wrote and the old render did not
/// have (MIS-0043): a child of `key` with values under it in the working tree, none in the old
/// render, and that is a table (its values are deeper than the child itself). A new version of
/// a layer that starts to patch `key` leaves such a table as it is.
fn owner_tables<L>(
    key: &[String],
    old: &BTreeMap<Vec<String>, L>,
    working: &BTreeMap<Vec<String>, L>,
) -> BTreeSet<Vec<String>> {
    let depth = key.len() + 1;
    let child = |path: &Vec<String>| path.get(..depth).map(<[String]>::to_vec);
    let in_old: BTreeSet<Vec<String>> = old.keys().filter_map(child).collect();
    working
        .keys()
        .filter(|path| path.len() > depth)
        .filter_map(child)
        .filter(|table| !in_old.contains(table))
        .collect()
}

/// The owner's table of [`owner_tables`] that holds `path`, if any.
fn owner_table_of<'a>(
    key: &[String],
    path: &[String],
    owners: &'a BTreeSet<Vec<String>>,
) -> Option<&'a Vec<String>> {
    let table = path.get(..key.len() + 1)?;
    owners.iter().find(|owner| owner.as_slice() == table)
}

struct Sides<'a> {
    o: Option<&'a str>,
    w: &'a str,
    n: Option<&'a str>,
}

fn merge_document<D: Document>(
    file: &str,
    keys: &[String],
    sides: &Sides<'_>,
    recorded: &[String],
    take_theirs: bool,
) -> Result<KeyMerge> {
    let old = D::parse(file, sides.o.unwrap_or(""))?;
    let new = D::parse(file, sides.n.unwrap_or(""))?;
    let mut working = D::parse(file, sides.w)?;
    let mut conflicts = Vec::new();
    let mut kept = Vec::new();
    let mut owned = Vec::new();
    let mut edited = false;
    let mut done: BTreeSet<Vec<String>> = BTreeSet::new();
    let wanted: BTreeSet<Vec<String>> = keys
        .iter()
        .map(|key| segments(key).into_iter().map(str::to_owned).collect())
        .collect();
    let recorded: Vec<Vec<String>> = recorded
        .iter()
        .map(|table| segments(table).into_iter().map(str::to_owned).collect())
        .collect();
    for key in &wanted {
        // A table recorded as the owner's is not the layer's in the old render either: the
        // owner's table replaced it. It stays the owner's while it is in the working tree, and
        // the layer's comes back once the owner deletes it.
        let mine = |path: &Vec<String>| {
            recorded.iter().any(|table| {
                table.len() == key.len() + 1 && table.starts_with(key) && path.starts_with(table)
            })
        };
        let mut from_old = old.leaves(key);
        from_old.retain(|path, _| !mine(path));
        let from_new = new.leaves(key);
        let from_working = working.leaves(key);
        let owners = owner_tables(key, &from_old, &from_working);
        for table in &owners {
            // A table the owner wrote where the old render had nothing: it is theirs, and it
            // is reported when the layer would have written it otherwise.
            let under = |path: &&Vec<String>| path.starts_with(table);
            let written_upstream = from_new.keys().any(|path| under(&path));
            let differs = written_upstream
                && from_working
                    .keys()
                    .chain(from_new.keys())
                    .filter(under)
                    .any(|path| !same_option::<D>(from_working.get(path), from_new.get(path)));
            if differs {
                kept.push(table.join("."));
            }
            if differs || recorded.contains(table) {
                owned.push(table.join("."));
            }
        }
        let paths: BTreeSet<&Vec<String>> = from_old.keys().chain(from_new.keys()).collect();
        for path in paths {
            if !done.insert(path.clone()) {
                continue;
            }
            if owner_table_of(key, path, &owners).is_some() {
                continue;
            }
            let (ov, wv, nv) = (
                from_old.get(path),
                from_working.get(path),
                from_new.get(path),
            );
            let name = path.join(".");
            if same_option::<D>(wv, ov) {
                if !same_option::<D>(nv, ov) {
                    apply_change(&mut working, file, path, nv)?;
                    edited = true;
                }
            } else if nv.is_none() && ov.is_some() {
                // Gone upstream and edited locally: it stays, and the update says so.
                if wv.is_some() {
                    kept.push(name);
                }
            } else if same_option::<D>(nv, ov) || same_option::<D>(nv, wv) {
                // Unchanged upstream, or the same change on both sides.
            } else {
                conflicts.push(KeyConflict {
                    key: name,
                    yours: wv.map(D::show),
                    theirs: nv.map(D::show),
                });
                if take_theirs {
                    apply_change(&mut working, file, path, nv)?;
                    edited = true;
                }
            }
        }
    }
    Ok(KeyMerge {
        text: if edited {
            working.print()
        } else {
            sides.w.to_owned()
        },
        conflicts,
        kept,
        owned,
    })
}

/// Merges the keys that layers patch into a native file, key by key (design/04 section 5.2).
///
/// `keys` are the dotted paths of the patches of the old and of the new layers, `o` and `n`
/// the files they rendered (`None` for a file that was not rendered), `w` the working tree.
/// For each value under a patched key: untouched in `w` takes `n`'s value (set or remove);
/// changed in `w` and not in `n` is kept; changed on both sides to different values is a
/// conflict, which keeps `w`'s value unless `take_theirs`. The other keys, the comments and
/// the order are those of `w`, byte for byte.
///
/// # Errors
///
/// A file is not valid TOML or JSON, or a patched key is reached through a value that is not a
/// table or an object.
pub fn merge_keys(
    file: &str,
    format: PatchFormat,
    keys: &[String],
    o: Option<&str>,
    w: &str,
    n: Option<&str>,
    take_theirs: bool,
) -> Result<KeyMerge> {
    merge_keys_kept(file, format, keys, (o, w, n), &[], take_theirs)
}

/// [`merge_keys`], with the tables of `recorded` (dotted paths directly under a patched key)
/// that an earlier update kept as the owner's (MIS-0047). Such a table is the owner's whatever
/// the old render held there: while it is in `w` it is kept whole, and reported in
/// [`KeyMerge::kept`] when `n` would write it otherwise; once the owner deleted it, `n`'s
/// table is written. [`KeyMerge::owned`] says which tables to record for the next update.
///
/// # Errors
///
/// As [`merge_keys`].
pub fn merge_keys_kept(
    file: &str,
    format: PatchFormat,
    keys: &[String],
    (o, w, n): (Option<&str>, &str, Option<&str>),
    recorded: &[String],
    take_theirs: bool,
) -> Result<KeyMerge> {
    let sides = Sides { o, w, n };
    match format {
        PatchFormat::Toml => {
            merge_document::<TomlDocument>(file, keys, &sides, recorded, take_theirs)
        }
        PatchFormat::Json => {
            merge_document::<JsonDocument>(file, keys, &sides, recorded, take_theirs)
        }
    }
}

struct TomlDocument(DocumentMut);

fn clean(value: &TomlValue) -> TomlValue {
    let mut value = value.clone();
    *value.decor_mut() = Decor::default();
    value
}

fn walk_toml(item: &Item, path: Vec<String>, out: &mut BTreeMap<Vec<String>, TomlValue>) {
    match item {
        Item::Table(table) => {
            for (key, child) in table.iter() {
                let mut next = path.clone();
                next.push(key.to_owned());
                walk_toml(child, next, out);
            }
        }
        Item::Value(value) => {
            out.insert(path, clean(value));
        }
        Item::ArrayOfTables(_) | Item::None => {}
    }
}

impl Document for TomlDocument {
    type Leaf = TomlValue;

    fn parse(file: &str, text: &str) -> Result<Self> {
        text.parse::<DocumentMut>().map(Self).map_err(|error| {
            failure(
                file,
                format!("the file is not valid TOML: {error}"),
                "fix the file, or the template of the patching layer",
            )
        })
    }

    fn leaves(&self, key: &[String]) -> BTreeMap<Vec<String>, TomlValue> {
        let mut out = BTreeMap::new();
        let mut item = self.0.as_item();
        for part in key {
            match item.get(part) {
                Some(next) => item = next,
                None => return out,
            }
        }
        walk_toml(item, key.to_vec(), &mut out);
        out
    }

    fn same(a: &TomlValue, b: &TomlValue) -> bool {
        a.to_string() == b.to_string()
    }

    fn show(leaf: &TomlValue) -> String {
        leaf.to_string()
    }

    fn set(&mut self, file: &str, path: &[String], leaf: &TomlValue) -> Result<()> {
        let blocked = |name: &str| {
            failure(
                file,
                format!("`{name}` is not a table"),
                "a patched key must be reached through tables",
            )
        };
        let Some((last, parents)) = path.split_last() else {
            return Err(failure(
                file,
                "the key path is empty".to_owned(),
                "name a key",
            ));
        };
        let has_content = !self.0.to_string().trim().is_empty();
        let mut table = self.0.as_table_mut();
        let mut created = false;
        for key in parents {
            if !table.contains_key(key) {
                let mut implicit = Table::new();
                implicit.set_implicit(true);
                table.insert(key, Item::Table(implicit));
                created = true;
            }
            table = table
                .get_mut(key)
                .and_then(Item::as_table_mut)
                .ok_or_else(|| blocked(key))?;
        }
        if let Some(existing) = table.get_mut(last) {
            let Item::Value(old) = existing else {
                return Err(blocked(last));
            };
            let mut value = leaf.clone();
            *value.decor_mut() = old.decor().clone();
            *old = value;
        } else {
            if created && has_content {
                table.decor_mut().set_prefix("\n");
            }
            table.insert(last, Item::Value(leaf.clone()));
        }
        Ok(())
    }

    fn remove(&mut self, file: &str, path: &[String]) -> Result<()> {
        let Some((last, parents)) = path.split_last() else {
            return Err(failure(
                file,
                "the key path is empty".to_owned(),
                "name a key",
            ));
        };
        let mut table = self.0.as_table_mut();
        for key in parents {
            let Some(next) = table.get_mut(key).and_then(Item::as_table_mut) else {
                return Ok(());
            };
            table = next;
        }
        table.remove(last);
        Ok(())
    }

    fn print(&self) -> String {
        self.0.to_string()
    }
}

struct JsonDocument(CstRootNode);

struct JsonLeaf {
    json: Json,
    text: String,
}

impl Clone for JsonLeaf {
    fn clone(&self) -> Self {
        Self {
            json: self.json.clone(),
            text: self.text.clone(),
        }
    }
}

fn walk_json(node: &CstNode, path: Vec<String>, out: &mut BTreeMap<Vec<String>, JsonLeaf>) {
    if let Some(object) = node.as_object() {
        for property in object.properties() {
            let (Some(name), Some(value)) = (property.decoded_name(), property.value()) else {
                continue;
            };
            let mut next = path.clone();
            next.push(name);
            walk_json(&value, next, out);
        }
    } else if let Some(json) = from_node(node) {
        out.insert(
            path,
            JsonLeaf {
                json,
                text: node.to_string().trim().to_owned(),
            },
        );
    }
}

impl Document for JsonDocument {
    type Leaf = JsonLeaf;

    fn parse(file: &str, text: &str) -> Result<Self> {
        CstRootNode::parse(text, &ParseOptions::default())
            .map(Self)
            .map_err(|error| {
                failure(
                    file,
                    format!("the file is not valid JSON: {error}"),
                    "fix the file, or the template of the patching layer",
                )
            })
    }

    fn leaves(&self, key: &[String]) -> BTreeMap<Vec<String>, JsonLeaf> {
        let mut out = BTreeMap::new();
        let Some(mut node) = self.0.value() else {
            return out;
        };
        for part in key {
            let next = node
                .as_object()
                .and_then(|object| object.get(part))
                .and_then(|property| property.value());
            match next {
                Some(next) => node = next,
                None => return out,
            }
        }
        walk_json(&node, key.to_vec(), &mut out);
        out
    }

    fn same(a: &JsonLeaf, b: &JsonLeaf) -> bool {
        a.json == b.json
    }

    fn show(leaf: &JsonLeaf) -> String {
        leaf.text.clone()
    }

    fn set(&mut self, file: &str, path: &[String], leaf: &JsonLeaf) -> Result<()> {
        let blocked = |name: &str| {
            failure(
                file,
                format!("`{name}` is not an object"),
                "a patched key must be reached through objects",
            )
        };
        let Some((last, parents)) = path.split_last() else {
            return Err(failure(
                file,
                "the key path is empty".to_owned(),
                "name a key",
            ));
        };
        let mut object = self
            .0
            .object_value_or_create()
            .ok_or_else(|| blocked("the file"))?;
        for key in parents {
            object = object
                .object_value_or_create(key)
                .ok_or_else(|| blocked(key))?;
        }
        match object.get(last) {
            Some(property) => property.set_value(to_input(&leaf.json)),
            None => {
                object.append(last, to_input(&leaf.json));
            }
        }
        Ok(())
    }

    fn remove(&mut self, _file: &str, path: &[String]) -> Result<()> {
        let Some((last, parents)) = path.split_last() else {
            return Ok(());
        };
        let Some(mut object) = self.0.object_value() else {
            return Ok(());
        };
        for key in parents {
            let Some(next) = object.object_value(key) else {
                return Ok(());
            };
            object = next;
        }
        if let Some(property) = object.get(last) {
            property.remove();
        }
        Ok(())
    }

    fn print(&self) -> String {
        self.0.to_string()
    }
}

// ----- Edits of a migration (design/04 section 8) -----

fn toml_to_edit(value: &toml::Value) -> std::result::Result<TomlValue, String> {
    Ok(match value {
        toml::Value::String(text) => TomlValue::from(text.as_str()),
        toml::Value::Integer(number) => TomlValue::from(*number),
        toml::Value::Float(number) => TomlValue::from(*number),
        toml::Value::Boolean(flag) => TomlValue::from(*flag),
        toml::Value::Datetime(date) => date
            .to_string()
            .parse::<TomlValue>()
            .map_err(|error| format!("`{date}` is not a TOML date: {error}"))?,
        toml::Value::Array(items) => {
            let mut array = toml_edit::Array::new();
            for item in items {
                array.push(toml_to_edit(item)?);
            }
            TomlValue::Array(array)
        }
        toml::Value::Table(table) => {
            let mut inline = toml_edit::InlineTable::new();
            for (key, item) in table {
                inline.insert(key, toml_to_edit(item)?);
            }
            TomlValue::InlineTable(inline)
        }
    })
}

fn edit_to_toml(value: &TomlValue) -> Option<toml::Value> {
    Some(match value {
        TomlValue::String(text) => toml::Value::String(text.value().clone()),
        TomlValue::Integer(number) => toml::Value::Integer(*number.value()),
        TomlValue::Float(number) => toml::Value::Float(*number.value()),
        TomlValue::Boolean(flag) => toml::Value::Boolean(*flag.value()),
        TomlValue::Datetime(date) => toml::Value::Datetime(date.value().to_string().parse().ok()?),
        TomlValue::Array(array) => {
            toml::Value::Array(array.iter().map(edit_to_toml).collect::<Option<_>>()?)
        }
        TomlValue::InlineTable(table) => toml::Value::Table(
            table
                .iter()
                .map(|(key, item)| edit_to_toml(item).map(|value| (key.to_owned(), value)))
                .collect::<Option<_>>()?,
        ),
    })
}

fn item_to_toml(item: &Item) -> Option<toml::Value> {
    match item {
        Item::Value(value) => edit_to_toml(value),
        Item::Table(table) => Some(toml::Value::Table(
            table
                .iter()
                .map(|(key, item)| item_to_toml(item).map(|value| (key.to_owned(), value)))
                .collect::<Option<_>>()?,
        )),
        Item::ArrayOfTables(tables) => Some(toml::Value::Array(
            tables
                .iter()
                .map(|table| {
                    table
                        .iter()
                        .map(|(key, item)| item_to_toml(item).map(|value| (key.to_owned(), value)))
                        .collect::<Option<_>>()
                        .map(toml::Value::Table)
                })
                .collect::<Option<_>>()?,
        )),
        Item::None => None,
    }
}

fn message(error: &TemplateError) -> String {
    error.diagnostic.what.clone()
}

/// Sets the key `path` (dotted) of the TOML file `text` to `value`, keeping the comments, the
/// order and the layout of everything else (DEC-0048). `Ok(None)` when the key already has
/// the value: the edit is idempotent.
///
/// # Errors
///
/// The file is not TOML, the path crosses something that is not a table, or the value cannot
/// be written.
pub fn set_toml_key(
    text: &str,
    path: &str,
    value: &toml::Value,
) -> std::result::Result<Option<String>, String> {
    let mut document = TomlDocument::parse("the file", text).map_err(|e| message(&e))?;
    let keys: Vec<String> = segments(path).iter().map(|s| (*s).to_owned()).collect();
    let mut item = Some(document.0.as_item());
    for key in &keys {
        item = item.and_then(|current| current.get(key));
    }
    if item.and_then(item_to_toml).as_ref() == Some(value) {
        return Ok(None);
    }
    let leaf = toml_to_edit(value)?;
    document
        .set("the file", &keys, &leaf)
        .map_err(|e| message(&e))?;
    Ok(Some(document.print()))
}

fn toml_to_json(value: &toml::Value) -> std::result::Result<Json, String> {
    Ok(match value {
        toml::Value::String(text) => Json::String(text.clone()),
        toml::Value::Integer(number) => Json::Number(number.to_string()),
        toml::Value::Float(number) if number.is_finite() => Json::Number(number.to_string()),
        toml::Value::Float(number) => return Err(format!("`{number}` cannot be written in JSON")),
        toml::Value::Boolean(flag) => Json::Bool(*flag),
        toml::Value::Datetime(date) => {
            return Err(format!("the date `{date}` cannot be written in JSON"));
        }
        toml::Value::Array(items) => Json::Array(
            items
                .iter()
                .map(toml_to_json)
                .collect::<std::result::Result<_, _>>()?,
        ),
        toml::Value::Table(table) => Json::Object(
            table
                .iter()
                .map(|(key, item)| toml_to_json(item).map(|json| (key.clone(), json)))
                .collect::<std::result::Result<_, _>>()?,
        ),
    })
}

/// Like [`set_toml_key`], for a JSON file (comments and layout are kept, DEC-0048).
///
/// # Errors
///
/// The file is not JSON, the path crosses something that is not an object, or the value
/// cannot be written in JSON.
pub fn set_json_key(
    text: &str,
    path: &str,
    value: &toml::Value,
) -> std::result::Result<Option<String>, String> {
    let json = toml_to_json(value)?;
    let mut document = JsonDocument::parse("the file", text).map_err(|e| message(&e))?;
    let keys: Vec<String> = segments(path).iter().map(|s| (*s).to_owned()).collect();
    let mut node = document.0.value();
    for key in &keys {
        node = node
            .and_then(|current| current.as_object())
            .and_then(|object| object.get(key))
            .and_then(|property| property.value());
    }
    if node.as_ref().and_then(from_node).as_ref() == Some(&json) {
        return Ok(None);
    }
    let leaf = JsonLeaf {
        json,
        text: String::new(),
    };
    document
        .set("the file", &keys, &leaf)
        .map_err(|e| message(&e))?;
    Ok(Some(document.print()))
}

/// Replaces every match of `pattern` in `text` by `replacement` (`${name}` and `$1` refer to
/// groups). `Ok(None)` when nothing changes.
///
/// # Errors
///
/// `pattern` is not a regular expression.
pub fn replace_text(
    text: &str,
    pattern: &str,
    replacement: &str,
) -> std::result::Result<Option<String>, String> {
    let regex = regex::Regex::new(pattern).map_err(|error| error.to_string())?;
    let replaced = regex.replace_all(text, replacement);
    Ok(if replaced == text {
        None
    } else {
        Some(replaced.into_owned())
    })
}
