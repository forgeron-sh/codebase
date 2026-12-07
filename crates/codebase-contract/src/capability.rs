//! Capability files (`capabilities/<name>.toml`) and engine files (`engines/<name>.toml`) of a
//! layer (DEC-0071, DEC-0072, `design/19` sections 2 and 4). Data only: the command templates
//! are text that this crate checks and never runs.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use toml::Spanned;
use toml::de::DeTable;

use crate::diagnostic::{Diagnostic, Location, codes};
use crate::locate::{Locator, Seg};
use crate::parse::{Container, check_schema, from_serde, syntax, unknown_key};
use crate::suggest::closest;
use crate::validate::is_exact_version;

/// The schema versions of the two files.
pub const FILE_SCHEMA: u32 = 1;

/// The placeholders of a command template.
pub const PLACEHOLDERS: &[&str] = &["files", "project", "config"];

/// The output parsers an engine may name, each with the options it needs and the ones it
/// may take: `(name, required, optional)`.
pub const PARSERS: &[(&str, &[&str], &[&str])] = &[
    ("sarif", &[], &["fallback_path"]),
    ("cargo-json", &[], &[]),
    ("regex", &["pattern"], &["severity", "rule", "message"]),
    (
        "json-path",
        &["items", "path", "message"],
        &["line", "column", "severity", "rule"],
    ),
    ("unified-diff", &[], &["rule", "severity"]),
];

/// What a capability applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Files,
    Project,
    Repository,
}

/// What an engine may be asked.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Check,
    Fix,
}

impl Mode {
    /// The name as written in a file.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Fix => "fix",
        }
    }
}

/// How long a run takes, which hooks and `prefer` use to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Fast,
    Normal,
    Slow,
    Network,
}

/// What a run of a capability gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ResultKind {
    #[serde(rename = "diagnostics")]
    Diagnostics,
    #[serde(rename = "diagnostics+edits")]
    DiagnosticsEdits,
    #[serde(rename = "verdict")]
    Verdict,
}

/// A capability: a named duty of a project (`schema = 1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "capability file, schema 1")]
pub struct CapabilityFile {
    /// Must be 1.
    #[schemars(range(min = 1, max = 1))]
    pub schema: u32,
    /// Lowercase letters, digits and dashes, as the file name.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub scope: Scope,
    /// A non-empty subset of `check` and `fix`.
    pub modes: Vec<Mode>,
    /// Project selectors (`kind:`, `lang:`, `tag:`, `path:`) the capability can apply to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<String>,
    /// Defaults to `normal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<Speed>,
    pub result: ResultKind,
    /// The engine `engine = "recommended"` resolves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_engine: Option<String>,
}

/// Which files `{files}` stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FilesMode {
    #[serde(rename = "project")]
    Project,
    #[serde(rename = "staged")]
    Staged,
    #[serde(rename = "staged-or-project")]
    StagedOrProject,
}

/// How an engine runs one capability in one mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModeTable {
    /// A command template: `{files}`, `{project}` and `{config}` are the placeholders.
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<FilesMode>,
    /// `sarif`, `cargo-json`, `regex`, `json-path` or `unified-diff`; without it the exit
    /// code is the verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse: Option<String>,
    /// What the parser needs (`pattern` for `regex`; `items`, `path` and `message` for
    /// `json-path`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parse_options: BTreeMap<String, String>,
}

/// `[config]`: how the common settings become the engine's own config.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigTable {
    /// The name of a config renderer (`rustfmt-toml`): it renders the settings of the capability
    /// into the engine's own config, which `{config}` stands for (MIS-0100).
    pub render: String,
}

/// The versions the adapter was certified for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Certified {
    pub min: String,
    pub max: String,
}

/// An engine adapter: a tool manifest and how to use it as capabilities (`schema = 1`).
///
/// Besides the keys below, a table named after each capability of `provides`, holding a table
/// per mode: `[format.check]`, `[format.fix]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(title = "engine file, schema 1")]
pub struct EngineFile {
    /// Must be 1.
    #[schemars(range(min = 1, max = 1))]
    pub schema: u32,
    /// Lowercase letters, digits and dashes, as the file name.
    pub engine: String,
    /// The capabilities this engine provides.
    pub provides: Vec<String>,
    /// The name of a tool manifest (`docs/tools.md`); resolved by name, never fetched here.
    pub tool: String,
    /// Globs of the files the engine reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<Speed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<ConfigTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certified: Option<Certified>,
    /// The command tables, by capability and mode.
    #[serde(flatten)]
    pub tables: BTreeMap<String, BTreeMap<Mode, ModeTable>>,
}

/// The keys of the top level of an engine file that are not capability tables.
const ENGINE_KEYS: &[&str] = &[
    "schema",
    "engine",
    "provides",
    "tool",
    "selects",
    "speed",
    "config",
    "certified",
];

const MODE_TABLE_KEYS: &[&str] = &["run", "files", "parse", "parse_options"];

const SELECTOR_PREFIXES: &[&str] = &["kind:", "lang:", "tag:", "path:"];

fn key(name: &str) -> Seg {
    Seg::key(name)
}

/// A name of a capability, an engine or a tool: a lowercase word with dashes.
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && text.len() <= 40
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn is_selector(text: &str) -> bool {
    text == "*"
        || SELECTOR_PREFIXES.iter().any(|prefix| {
            text.strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty())
        })
}

/// Where a problem is, and what to say about it.
struct Reporter<'s, 'l, 'a, 'i> {
    src: &'s str,
    locator: &'l Locator<'a, 'i>,
    found: Vec<Diagnostic>,
}

impl Reporter<'_, '_, '_, '_> {
    fn value_at(&self, path: &[Seg]) -> Option<Location> {
        self.locator
            .value_span(path)
            .map(|span| Location::of_span(self.src, &span))
    }

    fn key_at(&self, path: &[Seg]) -> Option<Location> {
        self.locator
            .span(path)
            .map(|span| Location::of_span(self.src, &span))
    }

    fn push(
        &mut self,
        code: &'static str,
        what: String,
        why: &str,
        fix: String,
        at: Option<Location>,
    ) {
        self.found.push(Diagnostic::new(code, what, why, fix, at));
    }

    fn bad_name(&mut self, field: &str, name: &str, at: Option<Location>) {
        self.push(
            codes::INVALID_VALUE,
            format!("`{name}` is not a name for `{field}`"),
            "a name is a lowercase word with digits and dashes, at most 40 characters, starting with a letter",
            "write a name such as `format` or `static-analysis`".to_owned(),
            at,
        );
    }
}

/// The first problem of a command template: an unknown placeholder, or a brace that closes
/// nothing. `{{` and `}}` are literal braces.
fn template_problem(template: &str) -> Option<(String, Option<&'static str>)> {
    let mut chars = template.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        match c {
            '{' if chars.peek().map(|(_, n)| *n) == Some('{') => {
                chars.next();
            }
            '}' if chars.peek().map(|(_, n)| *n) == Some('}') => {
                chars.next();
            }
            '{' => {
                let rest = template.get(index + 1..).unwrap_or("");
                let Some(end) = rest.find('}') else {
                    return Some(("`{` is never closed".to_owned(), None));
                };
                let name = rest.get(..end).unwrap_or("");
                if !PLACEHOLDERS.contains(&name) {
                    let near = closest(name, PLACEHOLDERS);
                    return Some((format!("unknown placeholder `{{{name}}}`"), near));
                }
                for _ in 0..=end {
                    chars.next();
                }
            }
            '}' => return Some(("`}` closes nothing".to_owned(), None)),
            _ => {}
        }
    }
    None
}

fn version_parts(text: &str) -> Vec<u64> {
    text.split(['.', '-', '+'])
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn read<T: serde::de::DeserializeOwned>(
    src: &str,
) -> Result<(T, Spanned<DeTable<'_>>), Vec<Diagnostic>> {
    let table = DeTable::parse(src).map_err(|e| vec![syntax(src, &e)])?;
    let locator = Locator::new(&table);
    if let Some(diagnostic) = check_schema(src, &locator) {
        return Err(vec![diagnostic]);
    }
    let value = toml::from_str::<T>(src).map_err(|e| vec![from_serde(src, &locator, &e)])?;
    Ok((value, table))
}

/// Parses and validates a capability file.
///
/// # Errors
///
/// Every problem found, with a code, what, why, fix and location.
pub fn parse_capability(source: &str) -> Result<CapabilityFile, Vec<Diagnostic>> {
    let (file, table) = read::<CapabilityFile>(source)?;
    let locator = Locator::new(&table);
    let mut report = Reporter {
        src: source,
        locator: &locator,
        found: Vec::new(),
    };
    if !is_name(&file.name) {
        let at = report.value_at(&[key("name")]);
        report.bad_name("name", &file.name, at);
    }
    if file.modes.is_empty() {
        let at = report.value_at(&[key("modes")]);
        report.push(
            codes::INVALID_VALUE,
            "`modes` is empty".to_owned(),
            "a capability says what an engine may be asked: `check`, `fix` or both",
            "write `modes = [\"check\"]` or `modes = [\"check\", \"fix\"]`".to_owned(),
            at,
        );
    }
    for (index, selector) in file.selectors.iter().enumerate() {
        if !is_selector(selector) {
            let at = report.value_at(&[key("selectors"), Seg::Index(index)]);
            report.push(
                codes::INVALID_VALUE,
                format!("`{selector}` is not a project selector"),
                "selectors are `kind:<name>`, `lang:<name>`, `tag:<name>`, `path:<glob>` or `*` (DEC-0009)",
                "write a selector such as `lang:rust`".to_owned(),
                at,
            );
        }
    }
    if let Some(engine) = &file.recommended_engine
        && !is_name(engine)
    {
        let at = report.value_at(&[key("recommended_engine")]);
        report.bad_name("recommended_engine", engine, at);
    }
    if report.found.is_empty() {
        Ok(file)
    } else {
        Err(sorted(report.found))
    }
}

fn sorted(mut found: Vec<Diagnostic>) -> Vec<Diagnostic> {
    found.sort_by_key(|d| (d.location.map(|l| (l.line, l.column)), d.code));
    found
}

/// The unknown keys of an engine file, found before serde reads it: a key of the top level that
/// is neither known nor a table, a key of a mode table that is not one, a mode that is not
/// `check` or `fix`.
fn engine_unknown_keys(src: &str, table: &DeTable<'_>, provides: &[String]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, value) in table {
        let name_text = name.get_ref().as_ref();
        if ENGINE_KEYS.contains(&name_text) {
            continue;
        }
        let at = Some(Location::of_span(src, &name.span()));
        let Some(modes) = value.get_ref().as_table() else {
            let mut expected: Vec<&str> = ENGINE_KEYS.to_vec();
            expected.extend(provides.iter().map(String::as_str));
            found.push(unknown_key(name_text, &Container::Top, &expected, at));
            continue;
        };
        for (mode, body) in modes {
            let mode_text = mode.get_ref().as_ref();
            let mode_at = Some(Location::of_span(src, &mode.span()));
            if !["check", "fix"].contains(&mode_text) {
                let near = closest(mode_text, &["check", "fix"]);
                found.push(Diagnostic::new(
                    codes::ENGINE_MODE,
                    match near {
                        Some(near) => format!(
                            "`{name_text}.{mode_text}` is not a mode; did you mean `{near}`?"
                        ),
                        None => format!("`{name_text}.{mode_text}` is not a mode"),
                    },
                    "an engine runs a capability in the modes `check` and `fix`",
                    "name the table `check` or `fix`".to_owned(),
                    mode_at,
                ));
                continue;
            }
            if let Some(keys) = body.get_ref().as_table() {
                for (field, _) in keys {
                    let field_text = field.get_ref().as_ref();
                    if !MODE_TABLE_KEYS.contains(&field_text) {
                        found.push(unknown_key(
                            field_text,
                            &Container::Table(format!("{name_text}.{mode_text}")),
                            MODE_TABLE_KEYS,
                            Some(Location::of_span(src, &field.span())),
                        ));
                    }
                }
            }
        }
    }
    found
}

/// Parses and validates an engine file on its own: what it can check without the capabilities
/// (see [`check_engine`] for the rest).
///
/// # Errors
///
/// Every problem found, with a code, what, why, fix and location.
pub fn parse_engine(source: &str) -> Result<EngineFile, Vec<Diagnostic>> {
    let table = DeTable::parse(source).map_err(|e| vec![syntax(source, &e)])?;
    let provides: Vec<String> = table
        .get_ref()
        .get("provides")
        .and_then(|value| value.get_ref().as_array())
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.get_ref().as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let unknown = engine_unknown_keys(source, table.get_ref(), &provides);
    if !unknown.is_empty() {
        return Err(sorted(unknown));
    }
    let (file, table) = read::<EngineFile>(source)?;
    let locator = Locator::new(&table);
    let mut report = Reporter {
        src: source,
        locator: &locator,
        found: Vec::new(),
    };
    engine_shape(&file, &mut report);
    engine_tables(&file, &mut report);
    if report.found.is_empty() {
        Ok(file)
    } else {
        Err(sorted(report.found))
    }
}

fn engine_shape(file: &EngineFile, report: &mut Reporter<'_, '_, '_, '_>) {
    for (field, name) in [("engine", &file.engine), ("tool", &file.tool)] {
        if !is_name(name) {
            let at = report.value_at(&[key(field)]);
            report.bad_name(field, name, at);
        }
    }
    if file.provides.is_empty() {
        let at = report.value_at(&[key("provides")]);
        report.push(
            codes::INVALID_VALUE,
            "`provides` is empty".to_owned(),
            "an engine exists to provide capabilities",
            "list the capabilities the engine provides, such as `provides = [\"format\"]`"
                .to_owned(),
            at,
        );
    }
    for (index, name) in file.provides.iter().enumerate() {
        let at = report.value_at(&[key("provides"), Seg::Index(index)]);
        if !is_name(name) {
            report.bad_name("provides", name, at);
        } else if file
            .provides
            .iter()
            .take(index)
            .any(|earlier| earlier == name)
        {
            report.push(
                codes::DUPLICATE_ID,
                format!("`{name}` is listed twice in `provides`"),
                "an engine provides a capability once",
                format!("remove the second `{name}`"),
                at,
            );
        }
    }
    if let Some(config) = &file.config
        && !is_name(&config.render)
    {
        let at = report.value_at(&[key("config"), key("render")]);
        report.bad_name("config.render", &config.render, at);
    }
    if let Some(certified) = &file.certified {
        let mut exact = true;
        for field in ["min", "max"] {
            let text = if field == "min" {
                &certified.min
            } else {
                &certified.max
            };
            if !is_exact_version(text) {
                exact = false;
                let at = report.value_at(&[key("certified"), key(field)]);
                report.push(
                    codes::NOT_EXACT_VERSION,
                    format!("`certified.{field}` is `{text}`, which is not an exact version"),
                    "the certified range is made of exact versions, as the pins of the lock are",
                    "write a version such as `1.4.0`".to_owned(),
                    at,
                );
            }
        }
        if exact && version_parts(&certified.min) > version_parts(&certified.max) {
            let at = report.value_at(&[key("certified"), key("min")]);
            report.push(
                codes::INVALID_VALUE,
                format!(
                    "`certified.min` ({}) is above `certified.max` ({})",
                    certified.min, certified.max
                ),
                "a range runs from its lowest version to its highest",
                "swap the two versions, or fix the one that is wrong".to_owned(),
                at,
            );
        }
    }
}

fn engine_tables(file: &EngineFile, report: &mut Reporter<'_, '_, '_, '_>) {
    let provided: Vec<&str> = file.provides.iter().map(String::as_str).collect();
    for (capability, modes) in &file.tables {
        if !provided.contains(&capability.as_str()) {
            let near = closest(capability, &provided);
            let at = report.key_at(&[key(capability)]);
            let what = match near {
                Some(near) => format!(
                    "`[{capability}]` is a table for a capability this engine does not provide; did you mean `{near}`?"
                ),
                None => format!(
                    "`[{capability}]` is a table for a capability this engine does not provide"
                ),
            };
            report.push(
                codes::ENGINE_MODE,
                what,
                "the command tables are named after the capabilities of `provides`",
                format!("add `{capability}` to `provides`, or rename or remove the table"),
                at,
            );
            continue;
        }
        for (mode, table) in modes {
            let base = [key(capability), key(mode.as_str())];
            engine_command(capability, mode.as_str(), table, &base, report);
        }
    }
    for (index, name) in file.provides.iter().enumerate() {
        if !file.tables.contains_key(name) {
            let at = report.value_at(&[key("provides"), Seg::Index(index)]);
            report.push(
                codes::ENGINE_MODE,
                format!("`{name}` is provided but has no command table"),
                "an engine says how to run each capability it provides",
                format!("add a `[{name}.check]` table with a `run` template"),
                at,
            );
        }
    }
}

fn engine_command(
    capability: &str,
    mode: &str,
    table: &ModeTable,
    base: &[Seg],
    report: &mut Reporter<'_, '_, '_, '_>,
) {
    let at_of = |name: &str| {
        let mut path = base.to_vec();
        path.push(key(name));
        path
    };
    let shown = format!("{capability}.{mode}");
    if table.run.trim().is_empty() {
        let at = report.value_at(&at_of("run"));
        report.push(
            codes::INVALID_VALUE,
            format!("`{shown}.run` is empty"),
            "a command table says what to run",
            "write the command template, such as `run = \"tool --check {files}\"`".to_owned(),
            at,
        );
    } else if let Some((problem, near)) = template_problem(&table.run) {
        let at = report.value_at(&at_of("run"));
        let what = match near {
            Some(near) => format!("{problem} in `{shown}.run`; did you mean `{{{near}}}`?"),
            None => format!("{problem} in `{shown}.run`"),
        };
        report.push(
            codes::ENGINE_PLACEHOLDER,
            what,
            "a template knows `{files}`, `{project}` and `{config}`; a literal brace is written `{{` or `}}`",
            "use one of the three placeholders".to_owned(),
            at,
        );
    }
    engine_parser(&shown, table, &at_of("parse"), report);
}

fn engine_parser(
    shown: &str,
    table: &ModeTable,
    parse_at: &[Seg],
    report: &mut Reporter<'_, '_, '_, '_>,
) {
    let names: Vec<&str> = PARSERS.iter().map(|(name, _, _)| *name).collect();
    let Some(parser) = table.parse.as_deref() else {
        if !table.parse_options.is_empty() {
            let mut path = parse_at.to_vec();
            path.pop();
            path.push(key("parse_options"));
            let at = report.key_at(&path);
            report.push(
                codes::ENGINE_PARSER,
                format!("`{shown}` has `parse_options` and no `parse`"),
                "the options belong to a parser",
                "name the parser, or remove the options".to_owned(),
                at,
            );
        }
        return;
    };
    let at = report.value_at(parse_at);
    let Some((_, required, optional)) = PARSERS.iter().find(|(name, _, _)| *name == parser) else {
        let near = closest(parser, &names);
        let what = match near {
            Some(near) => format!(
                "`{parser}` is not an output parser (in `{shown}.parse`); did you mean `{near}`?"
            ),
            None => format!("`{parser}` is not an output parser (in `{shown}.parse`)"),
        };
        report.push(
            codes::ENGINE_PARSER,
            what,
            "Codebase ships a fixed list of parsers, each tested on real output",
            format!("use one of {}", names.join(", ")),
            at,
        );
        return;
    };
    for needed in *required {
        if !table.parse_options.contains_key(*needed) {
            report.push(
                codes::ENGINE_PARSER,
                format!("the parser `{parser}` of `{shown}` needs the option `{needed}`"),
                "a parser that reads free text or JSON cannot guess where the fields are",
                format!("add `parse_options = {{ {needed} = \"...\" }}`"),
                at,
            );
        }
    }
    for given in table.parse_options.keys() {
        if !required.contains(&given.as_str()) && !optional.contains(&given.as_str()) {
            let mut known: Vec<&str> = required.to_vec();
            known.extend(optional.iter());
            let hint = if known.is_empty() {
                "it takes none".to_owned()
            } else {
                format!("it takes {}", known.join(", "))
            };
            report.push(
                codes::ENGINE_PARSER,
                format!("the parser `{parser}` of `{shown}` has no option `{given}`; {hint}"),
                "an option no parser reads would silently do nothing",
                format!("remove `{given}`"),
                at,
            );
        }
    }
}

/// The problems of an engine file that need the capabilities the layers define: a `provides`
/// that names none, a mode the capability does not allow.
#[must_use]
pub fn check_engine(
    source: &str,
    engine: &EngineFile,
    capabilities: &BTreeMap<String, CapabilityFile>,
) -> Vec<Diagnostic> {
    let Ok(table) = DeTable::parse(source) else {
        return Vec::new();
    };
    let locator = Locator::new(&table);
    let mut report = Reporter {
        src: source,
        locator: &locator,
        found: Vec::new(),
    };
    let known: Vec<&str> = capabilities.keys().map(String::as_str).collect();
    for (index, name) in engine.provides.iter().enumerate() {
        let Some(capability) = capabilities.get(name) else {
            report.push(
                codes::CAPABILITY_UNKNOWN,
                unknown_capability(name, &known),
                "an engine can only provide a capability that a layer defines",
                format!("define `capabilities/{name}.toml` in a layer, or fix the name"),
                report.value_at(&[key("provides"), Seg::Index(index)]),
            );
            continue;
        };
        for mode in engine.tables.get(name).into_iter().flat_map(BTreeMap::keys) {
            if !capability.modes.contains(mode) {
                let allowed: Vec<&str> = capability.modes.iter().map(|m| m.as_str()).collect();
                report.push(
                    codes::ENGINE_MODE,
                    format!(
                        "`{name}.{}` is a mode the capability `{name}` does not allow (it allows {})",
                        mode.as_str(),
                        allowed.join(", ")
                    ),
                    "an engine cannot be asked for more than its capability defines",
                    format!("remove `[{name}.{}]`, or add the mode to the capability", mode.as_str()),
                    report.key_at(&[key(name), key(mode.as_str())]),
                );
            }
        }
    }
    sorted(report.found)
}

/// "capability `x` is defined by no layer", with the closest known name.
#[must_use]
pub fn unknown_capability(name: &str, known: &[&str]) -> String {
    match closest(name, known) {
        Some(near) => format!("capability `{name}` is defined by no layer; did you mean `{near}`?"),
        None => format!("capability `{name}` is defined by no layer"),
    }
}

/// The JSON Schema of a capability file, committed at `schema/codebase-capability-1.json`.
#[must_use]
pub fn capability_json_schema() -> String {
    let schema = schemars::schema_for!(CapabilityFile);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The JSON Schema of an engine file, committed at `schema/codebase-engine-1.json`.
#[must_use]
pub fn engine_json_schema() -> String {
    let schema = schemars::schema_for!(EngineFile);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The names of capabilities that the contract uses and that no layer defines: the keys of
/// `[capabilities.*]` (of the repository, of a kind, of a project) and the entries of
/// `requires_capabilities`. `known` is every capability the layers define; `source` is the text
/// of the contract, where a problem is placed when the name is written in it.
#[must_use]
pub fn capability_name_problems(
    source: &str,
    contract: &crate::Contract,
    known: &[&str],
) -> Vec<Diagnostic> {
    let table = DeTable::parse(source).ok();
    let locator = table.as_ref().map(Locator::new);
    let at = |path: &[Seg], value: bool| -> Option<Location> {
        let locator = locator.as_ref()?;
        let span = if value {
            locator.value_span(path)
        } else {
            locator.span(path)
        };
        span.map(|span| Location::of_span(source, &span))
    };
    let mut found = Vec::new();
    let mut check = |name: &str, place: Option<Location>, where_: &str| {
        if !known.contains(&name) {
            found.push(Diagnostic::new(
                codes::CAPABILITY_UNKNOWN,
                format!("{} ({where_})", unknown_capability(name, known)),
                "a contract can only name a capability that a layer in `extends` defines (`capabilities/<name>.toml`)",
                "fix the name, or add the layer that defines the capability".to_owned(),
                place,
            ));
        }
    };
    for name in contract.capabilities.keys() {
        check(
            name,
            at(&[key("capabilities"), key(name)], false),
            "in `[capabilities]`",
        );
    }
    for (kind_name, kind) in &contract.kinds {
        for (index, name) in kind.requires_capabilities.iter().enumerate() {
            let path = [
                key("kinds"),
                key(kind_name),
                key("requires_capabilities"),
                Seg::Index(index),
            ];
            check(
                name,
                at(&path, true),
                &format!("in `kinds.{kind_name}.requires_capabilities`"),
            );
        }
        for name in kind.capabilities.keys() {
            let path = [key("kinds"), key(kind_name), key("capabilities"), key(name)];
            check(
                name,
                at(&path, false),
                &format!("in `kinds.{kind_name}.capabilities`"),
            );
        }
    }
    for (project, over) in &contract.project {
        for name in over.capabilities.keys() {
            let path = [key("project"), key(project), key("capabilities"), key(name)];
            check(
                name,
                at(&path, false),
                &format!("in `project.\"{project}\".capabilities`"),
            );
        }
    }
    sorted(found)
}
