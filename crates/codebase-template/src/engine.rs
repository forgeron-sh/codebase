//! The template engine behind one small surface (DEC-0013, DEC-0047): MiniJinja with strict
//! undefined variables, no access to the clock, the environment or the disk, `include` limited
//! to the layer, and the host filters `kebab`, `snake`, `pascal`, `spdx_header`, `toml_quote`,
//! `json_quote` and `semver_major`. Nothing else of MiniJinja leaks out of this crate.

use std::collections::BTreeMap;
use std::sync::Arc;

use minijinja::syntax::SyntaxConfig;
use minijinja::{Environment, Error, ErrorKind, UndefinedBehavior, Value};

use crate::error::{Result, TemplateError, codes};
use crate::layer::Layer;

/// A configured environment.
pub(crate) struct Engine {
    env: Environment<'static>,
}

/// The words of a text: runs of letters and digits, split again between a lowercase letter and
/// an uppercase one (`HelloWorld`) and before the last capital of an acronym (`HTTPServer`).
fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for (index, c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let previous = index.checked_sub(1).and_then(|i| chars.get(i));
        let next = chars.get(index + 1);
        let boundary = match previous {
            Some(p) if p.is_alphanumeric() => {
                (c.is_uppercase() && (p.is_lowercase() || p.is_ascii_digit()))
                    || (c.is_uppercase()
                        && p.is_uppercase()
                        && next.is_some_and(|n| n.is_lowercase()))
            }
            Some(_) | None => false,
        };
        if boundary && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.push(*c);
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn join_lower(text: &str, separator: &str) -> String {
    words(text)
        .iter()
        .map(|word| word.to_lowercase())
        .collect::<Vec<_>>()
        .join(separator)
}

fn kebab(text: &str) -> String {
    join_lower(text, "-")
}

fn snake(text: &str) -> String {
    join_lower(text, "_")
}

fn pascal(text: &str) -> String {
    words(text)
        .iter()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                }
                None => String::new(),
            }
        })
        .collect()
}

fn spdx_header(licence: &str, prefix: Option<&str>) -> String {
    format!(
        "{} SPDX-License-Identifier: {licence}",
        prefix.unwrap_or("#")
    )
}

/// A TOML basic string.
pub(crate) fn toml_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON string.
fn json_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn semver_major(version: &str) -> std::result::Result<i64, Error> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    let rest = trimmed.get(digits.len()..).unwrap_or("");
    if digits.is_empty() || !(rest.is_empty() || rest.starts_with(['.', '-', '+'])) {
        return Err(Error::new(
            ErrorKind::InvalidOperation,
            format!("`{version}` is not a semantic version"),
        ));
    }
    digits.parse::<i64>().map_err(|_| {
        Error::new(
            ErrorKind::InvalidOperation,
            format!("the major version of `{version}` is too large"),
        )
    })
}

/// A path inside the layer: relative, with no `..`, no `\`.
fn inside(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.split('/').any(|part| part == ".." || part.is_empty())
}

impl Engine {
    fn base(trim_blocks: bool, lstrip_blocks: bool) -> Environment<'static> {
        let mut env = Environment::new();
        env.set_undefined_behavior(UndefinedBehavior::Strict);
        env.set_auto_escape_callback(|_| minijinja::AutoEscape::None);
        env.set_auto_reload(false);
        env.set_debug(true);
        if let Ok(syntax) = SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .trim_blocks(trim_blocks)
            .lstrip_blocks(lstrip_blocks)
            .build()
        {
            env.set_syntax(syntax);
        }
        env.add_filter("kebab", |text: &str| kebab(text));
        env.add_filter("snake", |text: &str| snake(text));
        env.add_filter("pascal", |text: &str| pascal(text));
        env.add_filter("spdx_header", |text: &str, prefix: Option<&str>| {
            spdx_header(text, prefix)
        });
        env.add_filter("toml_quote", |text: &str| toml_quote(text));
        env.add_filter("json_quote", |text: &str| json_quote(text));
        env.add_filter("semver_major", |text: &str| semver_major(text));
        env
    }

    /// An engine with no loader: for defaults and `when` of values that are not files.
    pub(crate) fn plain() -> Self {
        Self {
            env: Self::base(false, false),
        }
    }

    /// An engine for the files of `layer`: `include` and `extends` read the layer only.
    pub(crate) fn for_layer(layer: &Layer) -> Self {
        let mut env = Self::base(layer.trim_blocks(), layer.lstrip_blocks());
        let tree: Arc<BTreeMap<String, Vec<u8>>> = Arc::clone(layer.tree());
        env.set_loader(move |name: &str| {
            if !inside(name) {
                return Ok(None);
            }
            Ok(tree
                .get(name)
                .and_then(|bytes| String::from_utf8(bytes.clone()).ok())
                .map(|text| text.replace("\r\n", "\n")))
        });
        Self { env }
    }

    /// Renders `source` (the text of `file`) with `context`.
    pub(crate) fn render(&self, file: &str, source: &str, context: &Value) -> Result<String> {
        let source = source.replace("\r\n", "\n");
        self.env
            .render_named_str(file, &source, context.clone())
            .map_err(|error| render_error(file, &source, &error))
    }

    /// Evaluates an expression (a `when`) to a boolean.
    pub(crate) fn truthy(&self, expression: &str, context: &Value) -> Result<bool> {
        self.env
            .compile_expression(expression)
            .and_then(|compiled| compiled.eval(context.clone()))
            .map(|value| value.is_true())
            .map_err(|error| render_error("layer.toml", expression, &error))
    }
}

fn render_error(file: &str, source: &str, error: &Error) -> TemplateError {
    let detail = error
        .detail()
        .map_or_else(|| format!("{:?}", error.kind()), str::to_owned);
    let named = error.name().unwrap_or(file);
    TemplateError::new(
        codes::RENDER,
        format!("cannot render `{named}`: {detail}"),
        "templates render with strict undefined variables, the host filters and nothing else (DEC-0013)",
        "define the variable as a question of the layer, or fix the template",
    )
    .at(file, source, error.line())
}
