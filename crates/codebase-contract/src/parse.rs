//! From text to a typed contract, or to diagnostics.

use toml::de::{DeTable, DeValue, Error as TomlError};

use crate::date::Date;
use crate::diagnostic::{Diagnostic, Location, codes};
use crate::locate::{Locator, Seg, render_path};
use crate::schema::{Contract, SUPPORTED_SCHEMAS};
use crate::suggest::closest;
use crate::validate::{self, ExtraChecks};

/// Where an unknown key was found.
pub(crate) enum Container {
    Top,
    Table(String),
    Unknown,
}

/// The diagnostic for a key the schema does not know.
pub(crate) fn unknown_key(
    name: &str,
    container: &Container,
    expected: &[&str],
    location: Option<Location>,
) -> Diagnostic {
    let place = match container {
        Container::Top => " at the top level".to_owned(),
        Container::Table(path) => format!(" in `{path}`"),
        Container::Unknown => String::new(),
    };
    let suggestion = closest(name, expected);
    let what = match suggestion {
        Some(s) => format!("unknown key `{name}`{place}; did you mean `{s}`?"),
        None => format!("unknown key `{name}`{place}"),
    };
    let fix = match (suggestion, expected.is_empty()) {
        (Some(s), _) => format!("rename `{name}` to `{s}`"),
        (None, true) => format!("remove `{name}`"),
        (None, false) => format!(
            "use one of the valid keys here: {}",
            expected
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Diagnostic::new(
        codes::UNKNOWN_KEY,
        what,
        "unknown keys are errors: a typo in a policy file must never silently disable a rule",
        fix,
        location,
    )
}

pub(crate) fn analyse(
    src: &str,
    today: Option<Date>,
    extra: Option<&ExtraChecks<'_>>,
) -> Result<Contract, Vec<Diagnostic>> {
    let table = DeTable::parse(src).map_err(|e| vec![syntax(src, &e)])?;
    let locator = Locator::new(&table);
    if let Some(diagnostic) = check_schema(src, &locator) {
        return Err(vec![diagnostic]);
    }
    let contract: Contract =
        toml::from_str(src).map_err(|e| vec![from_serde(src, &locator, &e)])?;
    let mut diagnostics = validate::validate(&contract, src, &locator, today, extra);
    if diagnostics.is_empty() {
        return Ok(contract);
    }
    diagnostics.sort_by_key(|d| (d.location.map(|l| (l.line, l.column)), d.code));
    Err(diagnostics)
}

pub(crate) fn syntax(src: &str, error: &TomlError) -> Diagnostic {
    let message = error.message().lines().next().unwrap_or("syntax error");
    Diagnostic::new(
        codes::SYNTAX,
        format!("invalid TOML: {message}"),
        "the contract is a TOML file",
        "fix the syntax at the position shown (https://toml.io)",
        error.span().map(|s| Location::of_span(src, &s)),
    )
}

fn kind_of(value: &DeValue<'_>) -> &'static str {
    if value.is_str() {
        "a string"
    } else if value.is_integer() {
        "an integer"
    } else if value.is_float() {
        "a float"
    } else if value.is_bool() {
        "a boolean"
    } else if value.is_datetime() {
        "a date"
    } else if value.is_array() {
        "an array"
    } else {
        "a table"
    }
}

/// `schema` is required, an integer, and one this version reads (design/02 section 7).
pub(crate) fn check_schema(src: &str, locator: &Locator<'_, '_>) -> Option<Diagnostic> {
    let Some(node) = locator.node(&[Seg::key("schema")]) else {
        return Some(Diagnostic::new(
            codes::MISSING_SCHEMA,
            "`schema` is missing",
            "a contract states the schema it follows, so that the tool can tell an old file from a new one",
            "add `schema = 1` as the first line",
            Some(Location {
                line: 1,
                column: 1,
                length: 1,
            }),
        ));
    };
    let location = Some(Location::of_span(src, &node.value.span()));
    let value = node.value.get_ref();
    let Some(integer) = value.as_integer() else {
        return Some(Diagnostic::new(
            codes::SCHEMA_NOT_INTEGER,
            format!("`schema` must be an integer, found {}", kind_of(value)),
            "the schema version is a number, never a string",
            "write `schema = 1`",
            location,
        ));
    };
    let supported = SUPPORTED_SCHEMAS.iter().copied().max().unwrap_or(1);
    let number = integer.as_str().replace('_', "").parse::<i64>().ok();
    match number {
        Some(n) if u32::try_from(n).is_ok_and(|n| SUPPORTED_SCHEMAS.contains(&n)) => None,
        Some(n) if n > i64::from(supported) => Some(Diagnostic::new(
            codes::UNSUPPORTED_SCHEMA,
            format!("schema {n} is newer than this version of codebase reads (schema {supported})"),
            "a contract of a newer schema may mean something this version does not know",
            format!("upgrade codebase to a version that reads schema {n}"),
            location,
        )),
        Some(n) => Some(Diagnostic::new(
            codes::UNSUPPORTED_SCHEMA,
            format!(
                "schema {n} is not a schema this version of codebase reads (schema {supported})"
            ),
            "schemas are numbered from 1",
            format!("write `schema = {supported}`"),
            location,
        )),
        None => Some(Diagnostic::new(
            codes::UNSUPPORTED_SCHEMA,
            format!("`schema = {}` is not a schema number", integer.as_str()),
            "schemas are small positive integers",
            format!("write `schema = {supported}`"),
            location,
        )),
    }
}

/// What serde's "unknown field" and "unknown variant" messages say.
struct Unknown<'m> {
    is_variant: bool,
    name: &'m str,
    expected: Vec<&'m str>,
}

impl<'m> Unknown<'m> {
    fn parse(message: &'m str) -> Option<Self> {
        let is_variant = message.starts_with("unknown variant `");
        if !is_variant && !message.starts_with("unknown field `") {
            return None;
        }
        let mut names = message.split('`').skip(1).step_by(2);
        let name = names.next()?;
        Some(Self {
            is_variant,
            name,
            expected: names.collect(),
        })
    }
}

pub(crate) fn from_serde(src: &str, locator: &Locator<'_, '_>, error: &TomlError) -> Diagnostic {
    let message = error.message();
    let span = error.span();
    let location = span.as_ref().map(|s| Location::of_span(src, s));
    let found = span.as_ref().and_then(|s| locator.path_of(s));
    if let Some(unknown) = Unknown::parse(message) {
        if unknown.is_variant {
            let path = found.map(|(path, _)| render_path(&path));
            return invalid_value(&unknown, path.as_deref(), location);
        }
        let container = match &found {
            Some((path, true)) => match path.split_last() {
                Some((_, [])) => Container::Top,
                Some((_, parent)) => Container::Table(render_path(parent)),
                None => Container::Unknown,
            },
            Some((_, false)) | None => Container::Unknown,
        };
        return unknown_key(unknown.name, &container, &unknown.expected, location);
    }
    let path = found.map(|(path, _)| render_path(&path));
    if message.starts_with("invalid type: string")
        && message.ends_with("expected struct ReadyWhen")
    {
        return Diagnostic::new(
            codes::INVALID_VALUE,
            match path.as_deref() {
                Some(path) if !path.is_empty() => {
                    format!("`{path}` is a table, not a string")
                }
                _ => "`ready_when` is a table, not a string".to_owned(),
            },
            "`ready_when` is a table of probes since DEC-0080; the string it was before never did anything",
            "write `ready_when = { port = 3000 }`, or `log = \"ready\"`, or `http = \"http://localhost:3000/health\"`, with an optional `timeout`",
            location,
        );
    }
    if let Some(key) = message
        .strip_prefix("missing field `")
        .and_then(|rest| rest.strip_suffix('`'))
    {
        let place = match path.as_deref() {
            Some("") | None => "at the top level".to_owned(),
            Some(path) => format!("in `{path}`"),
        };
        return Diagnostic::new(
            codes::INVALID_TYPE,
            format!("missing required key `{key}` {place}"),
            "the schema requires this key",
            format!("add `{key} = ...` {place}; the schema lists what it accepts"),
            location,
        );
    }
    let what = match path.as_deref() {
        Some(path) if !path.is_empty() => format!("`{path}`: {message}"),
        Some(_) | None => message.to_owned(),
    };
    Diagnostic::new(
        codes::INVALID_TYPE,
        what,
        "the value does not have the type the schema gives this key",
        "change the value to the expected type (see schema/codebase-1.json)",
        location,
    )
}

fn invalid_value(
    unknown: &Unknown<'_>,
    path: Option<&str>,
    location: Option<Location>,
) -> Diagnostic {
    let name = unknown.name;
    let subject = path.filter(|p| !p.is_empty()).map_or_else(
        || format!("invalid value `{name}`"),
        |p| format!("invalid value `{name}` for `{p}`"),
    );
    let suggestion = closest(name, &unknown.expected);
    let what = match suggestion {
        Some(s) => format!("{subject}; did you mean `{s}`?"),
        None => subject,
    };
    let fix = match suggestion {
        Some(s) => format!("write `{s}`"),
        None => format!(
            "use one of: {}",
            unknown
                .expected
                .iter()
                .map(|v| format!("`{v}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Diagnostic::new(
        codes::INVALID_VALUE,
        what,
        "this key takes one of a fixed set of values",
        fix,
        location,
    )
}
