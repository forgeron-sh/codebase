//! Capability files (`capabilities/<name>.toml`) and engine files (`engines/<name>.toml`) of a
//! layer (DEC-0071, DEC-0072, `design/19` sections 2 and 4). Data only: the command templates
//! are text that this crate checks and never runs.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::diagnostic::{Diagnostic, codes};

/// The schema versions of the two files.
pub const FILE_SCHEMA: u32 = 1;

/// The placeholders of a command template.
pub const PLACEHOLDERS: &[&str] = &["files", "project", "config"];

/// The output parsers an engine may name, each with the options it needs and the ones it
/// may take: `(name, required, optional)`.
pub const PARSERS: &[(&str, &[&str], &[&str])] = &[
    ("sarif", &[], &[]),
    ("cargo-json", &[], &[]),
    ("regex", &["pattern"], &["severity"]),
    (
        "json-path",
        &["items", "path", "message"],
        &["line", "column", "severity", "rule"],
    ),
    ("unified-diff", &[], &[]),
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
    /// The name of a config renderer (MIS-0100 fills them).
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

fn not_built() -> Vec<Diagnostic> {
    vec![Diagnostic::new(
        codes::INVALID_TYPE,
        "capability and engine files are not read yet",
        "MIS-0093 J1",
        "implement `parse_capability` and `parse_engine`",
        None,
    )]
}

/// Parses and validates a capability file.
///
/// # Errors
///
/// Every problem found, with a code, what, why, fix and location.
pub fn parse_capability(_source: &str) -> Result<CapabilityFile, Vec<Diagnostic>> {
    Err(not_built())
}

/// Parses and validates an engine file on its own: what it can check without the capabilities
/// (see [`check_engine`] for the rest).
///
/// # Errors
///
/// Every problem found, with a code, what, why, fix and location.
pub fn parse_engine(_source: &str) -> Result<EngineFile, Vec<Diagnostic>> {
    Err(not_built())
}

/// The problems of an engine file that need the capabilities the layers define: a `provides`
/// that names none, a mode the capability does not allow.
#[must_use]
pub fn check_engine(
    _source: &str,
    _engine: &EngineFile,
    _capabilities: &BTreeMap<String, CapabilityFile>,
) -> Vec<Diagnostic> {
    Vec::new()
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
