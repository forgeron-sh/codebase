//! Config renderers (MIS-0100, DEC-0072, `docs/capabilities.md`): the settings of a capability
//! become the engine's own config. Pure: the text of a native file is given, never read here.
//!
//! A renderer is named by `[config] render` of an engine file. It turns the common settings,
//! in the vocabulary of the capability, into the keys of the tool, then adds the engine's own
//! `native` settings, then those of the `native_file`. One key set by two of them is an error,
//! never a silent override. The bytes it returns are what the cache key holds.

use std::collections::BTreeMap;

use serde_json::Value;
use toml::Value as Toml;

use crate::suggest::closest;

/// The renderers there are, by the name an engine file gives `[config] render`.
pub const RENDERERS: &[&str] = &["rustfmt-toml", "oxfmt-json", "prettier-json"];

/// The names of the config files of the tool that the tool would read from the tree: the ones a
/// rendered config, given by path, makes it ignore. Empty for a renderer there is not.
#[must_use]
pub fn tool_files(renderer: &str) -> &'static [&'static str] {
    match renderer {
        RustfmtToml::NAME => &["rustfmt.toml", ".rustfmt.toml"],
        OxfmtJson::NAME => &[
            ".oxfmtrc.json",
            ".oxfmtrc.jsonc",
            "oxfmt.config.ts",
            "oxfmt.config.mts",
        ],
        PrettierJson::NAME => &[
            ".prettierrc",
            ".prettierrc.json",
            ".prettierrc.yml",
            ".prettierrc.yaml",
            ".prettierrc.json5",
            ".prettierrc.toml",
            ".prettierrc.js",
            ".prettierrc.cjs",
            ".prettierrc.mjs",
            ".prettierrc.ts",
            "prettier.config.js",
            "prettier.config.cjs",
            "prettier.config.mjs",
            "prettier.config.ts",
        ],
        _ => &[],
    }
}

/// The syntax of the config a renderer writes, for the messages (`TOML`, `JSON`).
#[must_use]
pub fn syntax(renderer: &str) -> &'static str {
    match renderer {
        OxfmtJson::NAME => OxfmtJson::SYNTAX,
        PrettierJson::NAME => PrettierJson::SYNTAX,
        _ => RustfmtToml::SYNTAX,
    }
}

/// What a setting of a vocabulary accepts.
enum Kind {
    /// An integer from `min` to `max`.
    Integer { min: i64, max: i64 },
    /// One of these words.
    Choice(&'static [&'static str]),
    /// A table of settings of its own: `indent = { style = "space", width = 2 }`.
    Table(&'static [(&'static str, Kind)]),
}

/// The vocabulary of `format` (DEC-0085 level 2): the settings of a formatter that most of them
/// have, in the words of the capability and not of a tool.
static FORMAT: &[(&str, Kind)] = &[
    ("line_width", Kind::Integer { min: 1, max: 1000 }),
    (
        "indent",
        Kind::Table(&[
            ("style", Kind::Choice(&["space", "tab"])),
            ("width", Kind::Integer { min: 1, max: 16 }),
        ]),
    ),
    ("quotes", Kind::Choice(&["double", "single"])),
    ("line_endings", Kind::Choice(&["lf", "crlf", "auto"])),
];

fn vocabulary(capability: &str) -> &'static [(&'static str, Kind)] {
    match capability {
        "format" => FORMAT,
        _ => &[],
    }
}

/// Every setting of a vocabulary by the name it is written with, `indent.width` for a key of a
/// table.
fn names(vocabulary: &[(&str, Kind)]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, kind) in vocabulary {
        match kind {
            Kind::Table(inner) => {
                found.extend(inner.iter().map(|(sub, _)| format!("{name}.{sub}")));
            }
            Kind::Integer { .. } | Kind::Choice(_) => found.push((*name).to_owned()),
        }
    }
    found
}

/// A setting that was translated: what was written, and the key of the tool it became.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated {
    /// `line_width`, `indent.width`.
    pub setting: String,
    /// The value as the contract wrote it, as TOML.
    pub value: String,
    /// The key of the tool's config: `max_width`.
    pub key: String,
    /// The value as the tool's config holds it, in the syntax of its config.
    pub rendered: String,
}

/// A key of the engine's own syntax that passed through, with its value in that syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
}

/// What a renderer made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendering {
    /// The name of the file: `rustfmt.toml`.
    pub file_name: &'static str,
    /// The bytes of the file.
    pub bytes: Vec<u8>,
    pub translated: Vec<Translated>,
    pub native: Vec<Entry>,
    pub native_file: Vec<Entry>,
}

/// Why the settings of a capability cannot be rendered. Each is found when the task is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// `[config] render` names a renderer there is not.
    UnknownRenderer { name: String },
    /// A setting the vocabulary of the capability does not have.
    UnknownSetting {
        capability: String,
        setting: String,
        closest: Option<String>,
        known: Vec<String>,
    },
    /// A value the setting does not accept.
    BadValue {
        setting: String,
        expected: String,
        found: String,
    },
    /// A setting of the vocabulary this renderer cannot translate.
    Untranslatable {
        renderer: String,
        setting: String,
        translated: Vec<String>,
    },
    /// A value of the vocabulary the renderer has no equivalent of (`auto` line endings for
    /// oxfmt): the setting itself is translated, `accepted` are the words it has.
    UntranslatableValue {
        renderer: String,
        setting: String,
        value: String,
        accepted: Vec<String>,
    },
    /// A key of the tool's config set by two sources.
    Twice {
        key: String,
        first: String,
        second: String,
    },
    /// A `native` value that the syntax of the config cannot hold.
    NativeValue { key: String },
    /// A `native_file` that is not in the syntax of the tool's config (TOML or JSON).
    NativeFileSyntax { path: String, problem: String },
}

/// The keys of a renderer's own config and how the settings of the vocabulary become them.
trait Renderer {
    const NAME: &'static str;
    const FILE: &'static str;
    /// The syntax of the config, for the messages.
    const SYNTAX: &'static str;
    /// A value of the config in the syntax of the tool.
    type Item;
    /// The key a setting (`indent.width`) becomes, `None` when this tool cannot say it.
    fn key(setting: &str) -> Option<&'static str>;
    /// The value for the key; `None` when the tool has no equivalent of this value.
    fn value(setting: &str, value: &Value) -> Option<Self::Item>;
    /// A `native` value as a value of the config; `None` when the syntax cannot hold it.
    fn native(value: &Value) -> Option<Self::Item>;
    /// A value as the text a message shows.
    fn text(item: &Self::Item) -> String;
    /// The top-level keys of a `native_file`, in the syntax of the tool.
    fn parse_file(text: &str) -> Result<Vec<(String, Self::Item)>, String>;
    /// The file: what the settings, `native` and the `native_file` gave, in this order.
    fn write(capability: &str, body: &[(String, Self::Item)]) -> String;
}

struct RustfmtToml;

impl Renderer for RustfmtToml {
    const NAME: &'static str = "rustfmt-toml";
    const FILE: &'static str = "rustfmt.toml";
    const SYNTAX: &'static str = "TOML";
    type Item = Toml;

    fn key(setting: &str) -> Option<&'static str> {
        match setting {
            "line_width" => Some("max_width"),
            "indent.style" => Some("hard_tabs"),
            "indent.width" => Some("tab_spaces"),
            "line_endings" => Some("newline_style"),
            // The stable rustfmt has no quote style: `quote_style` is unstable.
            _ => None,
        }
    }

    fn value(setting: &str, value: &Value) -> Option<Toml> {
        match setting {
            "line_width" | "indent.width" => value.as_i64().map(Toml::Integer),
            "indent.style" => match value.as_str()? {
                "tab" => Some(Toml::Boolean(true)),
                "space" => Some(Toml::Boolean(false)),
                _ => None,
            },
            "line_endings" => match value.as_str()? {
                "lf" => Some(Toml::String("Unix".to_owned())),
                "crlf" => Some(Toml::String("Windows".to_owned())),
                "auto" => Some(Toml::String("Auto".to_owned())),
                _ => None,
            },
            _ => None,
        }
    }

    fn native(value: &Value) -> Option<Toml> {
        to_toml(value)
    }

    fn text(item: &Toml) -> String {
        toml_text(item)
    }

    fn parse_file(text: &str) -> Result<Vec<(String, Toml)>, String> {
        let table: toml::Table = text
            .parse()
            .map_err(|error: toml::de::Error| error.message().to_owned())?;
        Ok(table.into_iter().collect())
    }

    fn write(capability: &str, body: &[(String, Toml)]) -> String {
        let mut text = format!(
            "# Rendered by codebase (renderer {}) from the settings of `{capability}`.\n\
             # Do not edit: change `[capabilities.{capability}]` in codebase.toml.\n",
            Self::NAME
        );
        for (key, value) in body {
            write_key(&mut text, key);
            text.push_str(" = ");
            write_value(&mut text, value);
            text.push('\n');
        }
        text
    }
}

/// The keys of Prettier's options, which oxfmt reads as they are (its configuration file is
/// Prettier's, with a few more keys): `auto` for `endOfLine` is Prettier's alone.
fn prettier_key(setting: &str) -> Option<&'static str> {
    match setting {
        "line_width" => Some("printWidth"),
        "indent.style" => Some("useTabs"),
        "indent.width" => Some("tabWidth"),
        "quotes" => Some("singleQuote"),
        "line_endings" => Some("endOfLine"),
        _ => None,
    }
}

fn prettier_value(setting: &str, value: &Value, auto: bool) -> Option<Value> {
    match setting {
        "line_width" | "indent.width" => value.as_i64().map(Value::from),
        "indent.style" => match value.as_str()? {
            "tab" => Some(Value::Bool(true)),
            "space" => Some(Value::Bool(false)),
            _ => None,
        },
        "quotes" => match value.as_str()? {
            "single" => Some(Value::Bool(true)),
            "double" => Some(Value::Bool(false)),
            _ => None,
        },
        "line_endings" => match value.as_str()? {
            "lf" => Some(Value::from("lf")),
            "crlf" => Some(Value::from("crlf")),
            "auto" if auto => Some(Value::from("auto")),
            _ => None,
        },
        _ => None,
    }
}

/// The top-level keys of a JSON object, for a `native_file`.
fn json_file(text: &str) -> Result<Vec<(String, Value)>, String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map.into_iter().collect()),
        Ok(_) => Err("is not a JSON object".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// A JSON object, a key to a line. An empty one is `{}`.
fn json_text(body: &[(String, Value)]) -> String {
    if body.is_empty() {
        return "{}\n".to_owned();
    }
    let lines: Vec<String> = body
        .iter()
        .map(|(key, value)| {
            let key = serde_json::to_string(key).unwrap_or_default();
            format!("  {key}: {value}")
        })
        .collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

struct OxfmtJson;

impl Renderer for OxfmtJson {
    const NAME: &'static str = "oxfmt-json";
    const FILE: &'static str = "oxfmtrc.json";
    const SYNTAX: &'static str = "JSON";
    type Item = Value;

    fn key(setting: &str) -> Option<&'static str> {
        prettier_key(setting)
    }

    // oxfmt reads `endOfLine` as `lf`, `crlf` or `cr`; `auto` is "not supported" and a
    // configuration error (its documentation, and the message it prints for it).
    fn value(setting: &str, value: &Value) -> Option<Value> {
        prettier_value(setting, value, false)
    }

    fn native(value: &Value) -> Option<Value> {
        Some(value.clone())
    }

    fn text(item: &Value) -> String {
        item.to_string()
    }

    fn parse_file(text: &str) -> Result<Vec<(String, Value)>, String> {
        json_file(text)
    }

    fn write(_capability: &str, body: &[(String, Value)]) -> String {
        json_text(body)
    }
}

struct PrettierJson;

impl Renderer for PrettierJson {
    const NAME: &'static str = "prettier-json";
    const FILE: &'static str = "prettierrc.json";
    const SYNTAX: &'static str = "JSON";
    type Item = Value;

    fn key(setting: &str) -> Option<&'static str> {
        prettier_key(setting)
    }

    fn value(setting: &str, value: &Value) -> Option<Value> {
        prettier_value(setting, value, true)
    }

    fn native(value: &Value) -> Option<Value> {
        Some(value.clone())
    }

    fn text(item: &Value) -> String {
        item.to_string()
    }

    fn parse_file(text: &str) -> Result<Vec<(String, Value)>, String> {
        json_file(text)
    }

    fn write(_capability: &str, body: &[(String, Value)]) -> String {
        json_text(body)
    }
}

/// The text of a value of the contract, for a message.
fn shown(value: &Value) -> String {
    to_toml(value).map_or_else(|| value.to_string(), |v| toml_text(&v))
}

fn describe(kind: &Kind) -> String {
    match kind {
        Kind::Integer { min, max } => format!("an integer from {min} to {max}"),
        Kind::Choice(words) => format!(
            "one of {}",
            words
                .iter()
                .map(|w| format!("\"{w}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Kind::Table(_) => "a table".to_owned(),
    }
}

fn accepts(kind: &Kind, value: &Value) -> bool {
    match kind {
        Kind::Integer { min, max } => value
            .as_i64()
            .is_some_and(|number| (*min..=*max).contains(&number)),
        Kind::Choice(words) => value.as_str().is_some_and(|word| words.contains(&word)),
        Kind::Table(_) => value.is_object(),
    }
}

/// The settings checked against the vocabulary of the capability, as `(name, value)` leaves in
/// the order of the vocabulary.
fn leaves(
    capability: &str,
    settings: &BTreeMap<String, Value>,
) -> Result<Vec<(String, Value)>, RenderError> {
    let vocabulary = vocabulary(capability);
    let known = names(vocabulary);
    let known_refs: Vec<&str> = known.iter().map(String::as_str).collect();
    let unknown = |setting: &str| RenderError::UnknownSetting {
        capability: capability.to_owned(),
        setting: setting.to_owned(),
        closest: closest(setting, &known_refs).map(str::to_owned),
        known: known.clone(),
    };
    let mut found: Vec<(String, Value)> = Vec::new();
    for (name, value) in settings {
        let Some((_, kind)) = vocabulary.iter().find(|(word, _)| word == name) else {
            // A key that is a setting of a table, written flat, is the nearest word too.
            return Err(unknown(name));
        };
        match kind {
            Kind::Table(inner) => {
                let Value::Object(table) = value else {
                    return Err(RenderError::BadValue {
                        setting: name.clone(),
                        expected: describe(kind),
                        found: shown(value),
                    });
                };
                for (sub, subvalue) in table {
                    let path = format!("{name}.{sub}");
                    let Some((_, subkind)) = inner.iter().find(|(word, _)| word == sub) else {
                        return Err(unknown(&path));
                    };
                    if !accepts(subkind, subvalue) {
                        return Err(RenderError::BadValue {
                            setting: path,
                            expected: describe(subkind),
                            found: shown(subvalue),
                        });
                    }
                    found.push((path, subvalue.clone()));
                }
            }
            Kind::Integer { .. } | Kind::Choice(_) => {
                if !accepts(kind, value) {
                    return Err(RenderError::BadValue {
                        setting: name.clone(),
                        expected: describe(kind),
                        found: shown(value),
                    });
                }
                found.push((name.clone(), value.clone()));
            }
        }
    }
    found.sort_by_key(|(name, _)| known.iter().position(|word| word == name));
    Ok(found)
}

/// A value of the contract as a TOML value; `None` for what TOML cannot hold.
fn to_toml(value: &Value) -> Option<Toml> {
    match value {
        Value::Null => None,
        Value::Bool(flag) => Some(Toml::Boolean(*flag)),
        Value::Number(number) => number.as_i64().map(Toml::Integer).or_else(|| {
            if number.is_u64() {
                None
            } else {
                number.as_f64().map(Toml::Float)
            }
        }),
        Value::String(text) => Some(Toml::String(text.clone())),
        Value::Array(items) => items
            .iter()
            .map(to_toml)
            .collect::<Option<Vec<_>>>()
            .map(Toml::Array),
        Value::Object(map) => {
            let mut table = toml::Table::new();
            for (key, item) in map {
                table.insert(key.clone(), to_toml(item)?);
            }
            Some(Toml::Table(table))
        }
    }
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_key(out: &mut String, key: &str) {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        out.push_str(key);
    } else {
        write_string(out, key);
    }
}

fn write_value(out: &mut String, value: &Toml) {
    match value {
        Toml::String(text) => write_string(out, text),
        Toml::Integer(number) => out.push_str(&number.to_string()),
        Toml::Float(number) if number.is_nan() => out.push_str("nan"),
        Toml::Float(number) if number.is_infinite() => {
            out.push_str(if *number < 0.0 { "-inf" } else { "inf" });
        }
        Toml::Float(number) => out.push_str(&format!("{number:?}")),
        Toml::Boolean(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Toml::Datetime(moment) => out.push_str(&moment.to_string()),
        Toml::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Toml::Table(table) => {
            out.push_str("{ ");
            for (index, (key, item)) in table.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_key(out, key);
                out.push_str(" = ");
                write_value(out, item);
            }
            out.push_str(" }");
        }
    }
}

fn toml_text(value: &Toml) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

/// The renderer `name` for `capability`: its config as bytes, from the settings, the `native`
/// table and the text of the `native_file` (with the path it was read at, for the messages).
///
/// # Errors
///
/// A [`RenderError`] for the first problem: a renderer that does not exist, a setting outside
/// the vocabulary or with a value it does not accept, a setting or a value the renderer cannot
/// translate, a key set by two sources, a `native` value its syntax cannot hold, a `native_file`
/// that is not in its syntax.
pub fn render(
    name: &str,
    capability: &str,
    settings: &BTreeMap<String, Value>,
    native: &BTreeMap<String, Value>,
    native_file: Option<(&str, &str)>,
) -> Result<Rendering, RenderError> {
    match name {
        RustfmtToml::NAME => render_with::<RustfmtToml>(capability, settings, native, native_file),
        OxfmtJson::NAME => render_with::<OxfmtJson>(capability, settings, native, native_file),
        PrettierJson::NAME => {
            render_with::<PrettierJson>(capability, settings, native, native_file)
        }
        other => Err(RenderError::UnknownRenderer {
            name: other.to_owned(),
        }),
    }
}

/// The words of a `Choice` setting that the renderer has a value for.
fn accepted<R: Renderer>(capability: &str, setting: &str) -> Vec<String> {
    let top = setting.split('.').next().unwrap_or(setting);
    let Some((_, kind)) = vocabulary(capability).iter().find(|(word, _)| *word == top) else {
        return Vec::new();
    };
    let kind = match kind {
        Kind::Table(inner) => inner
            .iter()
            .find(|(sub, _)| format!("{top}.{sub}") == setting)
            .map(|(_, kind)| kind),
        Kind::Integer { .. } | Kind::Choice(_) => Some(kind),
    };
    match kind {
        Some(Kind::Choice(words)) => words
            .iter()
            .filter(|word| R::value(setting, &Value::from(**word)).is_some())
            .map(|word| (*word).to_owned())
            .collect(),
        Some(Kind::Integer { .. } | Kind::Table(_)) | None => Vec::new(),
    }
}

fn render_with<R: Renderer>(
    capability: &str,
    settings: &BTreeMap<String, Value>,
    native: &BTreeMap<String, Value>,
    native_file: Option<(&str, &str)>,
) -> Result<Rendering, RenderError> {
    let leaves = leaves(capability, settings)?;
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut claim = |key: &str, source: String| -> Result<(), RenderError> {
        match sources.get(key) {
            Some(first) => Err(RenderError::Twice {
                key: key.to_owned(),
                first: first.clone(),
                second: source,
            }),
            None => {
                sources.insert(key.to_owned(), source);
                Ok(())
            }
        }
    };
    let mut translated = Vec::new();
    let mut body: Vec<(String, R::Item)> = Vec::new();
    for (setting, value) in &leaves {
        let Some(key) = R::key(setting) else {
            let mut possible: Vec<String> = Vec::new();
            for known in names(vocabulary(capability)) {
                let top = known.split('.').next().unwrap_or(&known).to_owned();
                if R::key(&known).is_some() && !possible.contains(&top) {
                    possible.push(top);
                }
            }
            return Err(RenderError::Untranslatable {
                renderer: R::NAME.to_owned(),
                setting: setting.clone(),
                translated: possible,
            });
        };
        let Some(rendered) = R::value(setting, value) else {
            return Err(RenderError::UntranslatableValue {
                renderer: R::NAME.to_owned(),
                setting: setting.clone(),
                value: shown(value),
                accepted: accepted::<R>(capability, setting),
            });
        };
        claim(key, format!("the setting `{setting}`"))?;
        translated.push(Translated {
            setting: setting.clone(),
            value: shown(value),
            key: key.to_owned(),
            rendered: R::text(&rendered),
        });
        body.push((key.to_owned(), rendered));
    }
    let mut native_entries = Vec::new();
    for (key, value) in native {
        let Some(converted) = R::native(value) else {
            return Err(RenderError::NativeValue { key: key.clone() });
        };
        claim(key, format!("`native.{key}`"))?;
        native_entries.push(Entry {
            key: key.clone(),
            value: R::text(&converted),
        });
        body.push((key.clone(), converted));
    }
    let mut file_entries = Vec::new();
    if let Some((path, text)) = native_file {
        let entries = R::parse_file(text).map_err(|problem| RenderError::NativeFileSyntax {
            path: path.to_owned(),
            problem,
        })?;
        for (key, value) in entries {
            claim(&key, format!("the `native_file` `{path}`"))?;
            file_entries.push(Entry {
                key: key.clone(),
                value: R::text(&value),
            });
            body.push((key, value));
        }
    }
    Ok(Rendering {
        file_name: R::FILE,
        bytes: R::write(capability, &body).into_bytes(),
        translated,
        native: native_entries,
        native_file: file_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    fn text(rendering: &Rendering) -> String {
        String::from_utf8(rendering.bytes.clone()).unwrap_or_default()
    }

    #[test]
    fn the_settings_of_format_become_the_keys_of_rustfmt() {
        let settings = map(&[
            ("line_width", Value::from(80)),
            ("indent", serde_json::json!({ "style": "tab", "width": 4 })),
            ("line_endings", Value::from("crlf")),
        ]);
        let rendering = render("rustfmt-toml", "format", &settings, &BTreeMap::new(), None);
        let Ok(rendering) = rendering else {
            panic!("{rendering:?}");
        };
        let body = text(&rendering);
        assert!(body.contains("max_width = 80\n"), "{body}");
        assert!(body.contains("hard_tabs = true\n"), "{body}");
        assert!(body.contains("tab_spaces = 4\n"), "{body}");
        assert!(body.contains("newline_style = \"Windows\"\n"), "{body}");
        assert_eq!(rendering.file_name, "rustfmt.toml");
        let keys: Vec<&str> = rendering
            .translated
            .iter()
            .map(|t| t.key.as_str())
            .collect();
        assert_eq!(
            keys,
            ["max_width", "hard_tabs", "tab_spaces", "newline_style"]
        );
    }

    #[test]
    fn the_same_input_is_the_same_bytes() {
        let settings = map(&[("line_width", Value::from(90))]);
        let native = map(&[("use_small_heuristics", Value::from("Max"))]);
        let one = render("rustfmt-toml", "format", &settings, &native, None);
        let two = render("rustfmt-toml", "format", &settings, &native, None);
        assert_eq!(one, two);
    }

    #[test]
    fn native_then_the_native_file_follow_the_settings() {
        let rendering = render(
            "rustfmt-toml",
            "format",
            &map(&[("line_width", Value::from(90))]),
            &map(&[("use_small_heuristics", Value::from("Max"))]),
            Some(("fmt.toml", "reorder_imports = false\n")),
        );
        let Ok(rendering) = rendering else {
            panic!("{rendering:?}");
        };
        let body = text(&rendering);
        let at = |needle: &str| body.find(needle).unwrap_or(usize::MAX);
        assert!(at("max_width") < at("use_small_heuristics"), "{body}");
        assert!(at("use_small_heuristics") < at("reorder_imports"), "{body}");
    }

    #[test]
    fn a_value_is_written_as_toml() {
        let native = map(&[
            ("a-string", Value::from("say \"hi\"\n")),
            ("an array", serde_json::json!([1, "two", true])),
            ("a table", serde_json::json!({ "x": 1.5 })),
        ]);
        let rendering = render("rustfmt-toml", "format", &BTreeMap::new(), &native, None);
        let Ok(rendering) = rendering else {
            panic!("{rendering:?}");
        };
        let body = text(&rendering);
        assert!(
            body.contains("a-string = \"say \\\"hi\\\"\\n\"\n"),
            "{body}"
        );
        assert!(
            body.contains("\"an array\" = [1, \"two\", true]\n"),
            "{body}"
        );
        assert!(body.contains("\"a table\" = { x = 1.5 }\n"), "{body}");
        // What was written parses back to the same values.
        let parsed: Result<toml::Table, _> = body.parse();
        assert!(parsed.is_ok(), "{body}");
    }

    #[test]
    fn a_setting_outside_the_vocabulary_names_the_closest_one() {
        let error = render(
            "rustfmt-toml",
            "format",
            &map(&[("line_widht", Value::from(80))]),
            &BTreeMap::new(),
            None,
        );
        assert!(
            matches!(
                &error,
                Err(RenderError::UnknownSetting { closest: Some(word), .. }) if word == "line_width"
            ),
            "{error:?}"
        );
        let error = render(
            "rustfmt-toml",
            "format",
            &map(&[("indent", serde_json::json!({ "stile": "tab" }))]),
            &BTreeMap::new(),
            None,
        );
        assert!(
            matches!(
                &error,
                Err(RenderError::UnknownSetting { closest: Some(word), .. }) if word == "indent.style"
            ),
            "{error:?}"
        );
    }

    #[test]
    fn a_capability_with_no_vocabulary_has_no_setting() {
        let error = render(
            "rustfmt-toml",
            "lint",
            &map(&[("level", Value::from("strict"))]),
            &BTreeMap::new(),
            None,
        );
        assert!(
            matches!(&error, Err(RenderError::UnknownSetting { known, .. }) if known.is_empty()),
            "{error:?}"
        );
    }

    #[test]
    fn a_value_outside_what_the_setting_accepts_is_refused() {
        for (setting, value) in [
            ("line_width", Value::from("wide")),
            ("line_width", Value::from(0)),
            ("line_width", Value::from(1_000_000)),
            ("indent", Value::from("two")),
            ("line_endings", Value::from("cr")),
        ] {
            let error = render(
                "rustfmt-toml",
                "format",
                &map(&[(setting, value.clone())]),
                &BTreeMap::new(),
                None,
            );
            assert!(
                matches!(&error, Err(RenderError::BadValue { .. })),
                "{setting} = {value}: {error:?}"
            );
        }
    }

    #[test]
    fn quotes_is_in_the_vocabulary_but_rustfmt_cannot_say_it() {
        let error = render(
            "rustfmt-toml",
            "format",
            &map(&[("quotes", Value::from("double"))]),
            &BTreeMap::new(),
            None,
        );
        let Err(RenderError::Untranslatable {
            renderer,
            setting,
            translated,
        }) = error
        else {
            panic!("{error:?}");
        };
        assert_eq!(renderer, "rustfmt-toml");
        assert_eq!(setting, "quotes");
        assert_eq!(translated, ["line_width", "indent", "line_endings"]);
    }

    #[test]
    fn a_key_set_twice_names_both_sources() {
        let error = render(
            "rustfmt-toml",
            "format",
            &map(&[("line_width", Value::from(80))]),
            &map(&[("max_width", Value::from(90))]),
            None,
        );
        let Err(RenderError::Twice { key, first, second }) = error else {
            panic!("{error:?}");
        };
        assert_eq!(key, "max_width");
        assert!(first.contains("line_width"), "{first}");
        assert!(second.contains("native"), "{second}");
        let error = render(
            "rustfmt-toml",
            "format",
            &BTreeMap::new(),
            &map(&[("edition", Value::from("2024"))]),
            Some(("fmt.toml", "edition = \"2021\"\n")),
        );
        assert!(
            matches!(&error, Err(RenderError::Twice { .. })),
            "{error:?}"
        );
    }

    #[test]
    fn a_native_file_that_is_not_toml_is_refused() {
        let error = render(
            "rustfmt-toml",
            "format",
            &BTreeMap::new(),
            &BTreeMap::new(),
            Some(("fmt.json", "{ \"a\": 1 }")),
        );
        assert!(
            matches!(&error, Err(RenderError::NativeFileSyntax { path, .. }) if path == "fmt.json"),
            "{error:?}"
        );
    }

    #[test]
    fn a_renderer_that_does_not_exist_is_refused() {
        let error = render("nope", "format", &BTreeMap::new(), &BTreeMap::new(), None);
        assert!(matches!(&error, Err(RenderError::UnknownRenderer { .. })));
    }

    #[test]
    fn every_renderer_listed_exists() {
        for name in RENDERERS {
            let rendering = render(name, "format", &BTreeMap::new(), &BTreeMap::new(), None);
            assert!(rendering.is_ok(), "{name}: {rendering:?}");
        }
        assert_eq!(RENDERERS, ["rustfmt-toml", "oxfmt-json", "prettier-json"]);
    }

    // ---- the JSON renderers of the TypeScript formatters (MIS-0101) ------------------------

    fn every_setting() -> BTreeMap<String, Value> {
        map(&[
            ("line_width", Value::from(80)),
            (
                "indent",
                serde_json::json!({ "style": "space", "width": 2 }),
            ),
            ("quotes", Value::from("double")),
            ("line_endings", Value::from("lf")),
        ])
    }

    /// What both formatters read the settings as: Prettier's option names, which oxfmt shares.
    const THE_SAME_CONFIG: &str = "{\n  \"printWidth\": 80,\n  \"useTabs\": false,\n  \"tabWidth\": 2,\n  \"singleQuote\": false,\n  \"endOfLine\": \"lf\"\n}\n";

    #[test]
    fn oxfmt_and_prettier_get_the_same_keys_and_values_for_the_same_settings() {
        for (renderer, file) in [
            ("oxfmt-json", "oxfmtrc.json"),
            ("prettier-json", "prettierrc.json"),
        ] {
            let rendering = render(renderer, "format", &every_setting(), &BTreeMap::new(), None);
            let Ok(rendering) = rendering else {
                panic!("{renderer}: {rendering:?}");
            };
            assert_eq!(text(&rendering), THE_SAME_CONFIG, "{renderer}");
            assert_eq!(rendering.file_name, file);
            let keys: Vec<&str> = rendering
                .translated
                .iter()
                .map(|t| t.key.as_str())
                .collect();
            assert_eq!(
                keys,
                [
                    "printWidth",
                    "useTabs",
                    "tabWidth",
                    "singleQuote",
                    "endOfLine"
                ],
                "{renderer}"
            );
        }
    }

    #[test]
    fn the_json_renderers_translate_each_value_of_the_vocabulary() {
        let settings = map(&[
            ("indent", serde_json::json!({ "style": "tab", "width": 4 })),
            ("quotes", Value::from("single")),
            ("line_endings", Value::from("crlf")),
        ]);
        for renderer in ["oxfmt-json", "prettier-json"] {
            let rendering = render(renderer, "format", &settings, &BTreeMap::new(), None);
            let Ok(rendering) = rendering else {
                panic!("{renderer}: {rendering:?}");
            };
            assert_eq!(
                text(&rendering),
                "{\n  \"useTabs\": true,\n  \"tabWidth\": 4,\n  \"singleQuote\": true,\n  \"endOfLine\": \"crlf\"\n}\n",
                "{renderer}"
            );
        }
    }

    #[test]
    fn no_setting_is_an_empty_object_and_the_same_input_the_same_bytes() {
        for renderer in ["oxfmt-json", "prettier-json"] {
            let one = render(renderer, "format", &BTreeMap::new(), &BTreeMap::new(), None);
            let two = render(renderer, "format", &BTreeMap::new(), &BTreeMap::new(), None);
            assert_eq!(one, two);
            let Ok(rendering) = one else {
                panic!("{renderer}: {one:?}");
            };
            assert_eq!(text(&rendering), "{}\n", "{renderer}");
        }
    }

    #[test]
    fn auto_line_endings_are_prettiers_and_not_oxfmts() {
        let settings = map(&[("line_endings", Value::from("auto"))]);
        let rendering = render("prettier-json", "format", &settings, &BTreeMap::new(), None);
        let Ok(rendering) = rendering else {
            panic!("{rendering:?}");
        };
        assert!(text(&rendering).contains("\"endOfLine\": \"auto\""));
        // oxfmt reads `endOfLine` as `lf`, `crlf` or `cr`, and `auto` is a configuration error.
        let error = render("oxfmt-json", "format", &settings, &BTreeMap::new(), None);
        let Err(RenderError::UntranslatableValue {
            renderer,
            setting,
            value,
            accepted,
        }) = error
        else {
            panic!("{error:?}");
        };
        assert_eq!(renderer, "oxfmt-json");
        assert_eq!(setting, "line_endings");
        assert_eq!(value, "\"auto\"");
        assert_eq!(accepted, ["lf", "crlf"]);
    }

    #[test]
    fn native_and_the_native_file_follow_the_settings_as_json() {
        let rendering = render(
            "prettier-json",
            "format",
            &map(&[("line_width", Value::from(90))]),
            &map(&[
                ("semi", Value::from(false)),
                (
                    "overrides",
                    serde_json::json!([{ "files": "*.md", "options": {} }]),
                ),
            ]),
            Some(("fmt.json", "{ \"trailingComma\": \"none\" }")),
        );
        let Ok(rendering) = rendering else {
            panic!("{rendering:?}");
        };
        assert_eq!(
            text(&rendering),
            "{\n  \"printWidth\": 90,\n  \"overrides\": [{\"files\":\"*.md\",\"options\":{}}],\n  \"semi\": false,\n  \"trailingComma\": \"none\"\n}\n"
        );
        assert_eq!(rendering.native.len(), 2);
        assert_eq!(rendering.native_file.len(), 1);
        // What was written parses back.
        let parsed: Result<Value, _> = serde_json::from_str(&text(&rendering));
        assert!(parsed.is_ok(), "{parsed:?}");
    }

    #[test]
    fn a_key_set_twice_is_refused_in_json_too() {
        let error = render(
            "oxfmt-json",
            "format",
            &map(&[("line_width", Value::from(80))]),
            &map(&[("printWidth", Value::from(90))]),
            None,
        );
        let Err(RenderError::Twice { key, first, second }) = error else {
            panic!("{error:?}");
        };
        assert_eq!(key, "printWidth");
        assert!(first.contains("line_width"), "{first}");
        assert!(second.contains("native"), "{second}");
    }

    #[test]
    fn a_native_file_that_is_not_a_json_object_is_refused() {
        for body in ["printWidth = 80\n", "[1, 2]", "{ \"a\": 1,, }", ""] {
            let error = render(
                "oxfmt-json",
                "format",
                &BTreeMap::new(),
                &BTreeMap::new(),
                Some(("fmt.toml", body)),
            );
            assert!(
                matches!(&error, Err(RenderError::NativeFileSyntax { path, .. }) if path == "fmt.toml"),
                "{body:?}: {error:?}"
            );
        }
    }

    #[test]
    fn the_syntax_and_the_ignored_files_of_each_renderer_are_known() {
        assert_eq!(syntax("rustfmt-toml"), "TOML");
        assert_eq!(syntax("oxfmt-json"), "JSON");
        assert_eq!(syntax("prettier-json"), "JSON");
        let oxfmt = tool_files("oxfmt-json");
        assert!(oxfmt.contains(&".oxfmtrc.json") && oxfmt.contains(&"oxfmt.config.ts"));
        let prettier = tool_files("prettier-json");
        assert!(prettier.contains(&".prettierrc") && prettier.contains(&"prettier.config.js"));
    }
}
