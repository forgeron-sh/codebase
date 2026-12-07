//! The report of `codebase explain engine` (MIS-0100): for each project, the engine that runs a
//! capability, the command with the rendered config filled in, what the settings became and what
//! passed through untouched, and the tool config files the rendered config makes the tool ignore.
//! `codebase-explain-engine/1`.

use schemars::JsonSchema;
use serde::Serialize;

/// The value of the `schema` field.
pub const EXPLAIN_ENGINE_SCHEMA: &str = "codebase-explain-engine/1";

/// A setting that was translated into a key of the engine's own config.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SettingLine {
    /// The setting as the vocabulary of the capability names it: `indent.width`.
    pub setting: String,
    /// The value as the contract wrote it, as TOML.
    pub value: String,
    /// The key it became in the engine's config.
    pub key: String,
    /// The value in the engine's config, as TOML.
    pub rendered: String,
}

/// A key of the engine's own config that passed through untouched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct NativeLine {
    pub key: String,
    /// The value, as TOML.
    pub value: String,
    /// `native` (written in the contract) or `native_file` (read from the file).
    pub source: String,
}

/// The config that was rendered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ConfigLine {
    pub renderer: String,
    /// From the root of the repository.
    pub path: String,
    /// SHA-256 of the bytes of the file, 64 lower-case hex digits.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: String,
}

/// One project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ExplainedProject {
    /// The path of the project from the root, `.` for the root.
    pub project: String,
    pub engine: String,
    /// The entry of the toolchain the engine runs with.
    pub tool: String,
    /// The pin of that entry: its version, or `unknown`.
    pub pin: String,
    /// The command of the task, `{config}` and `{project}` filled.
    pub command: String,
    /// The settings that were translated, in the order of the vocabulary.
    pub settings: Vec<SettingLine>,
    /// The keys that passed through untouched, `native` first, then the `native_file`.
    pub native: Vec<NativeLine>,
    /// The `native_file` of the settings, from the root; absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_file: Option<String>,
    /// The rendered config; absent when the engine names no renderer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<ConfigLine>,
    /// The tool config files of the tree that the rendered config makes the tool ignore, from the
    /// root, sorted.
    pub ignored: Vec<String>,
}

/// `codebase explain engine <capability>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct EngineExplanation {
    /// `codebase-explain-engine/1`.
    pub schema: String,
    pub capability: String,
    pub projects: Vec<ExplainedProject>,
}

impl EngineExplanation {
    #[must_use]
    pub fn new(capability: &str, projects: Vec<ExplainedProject>) -> Self {
        Self {
            schema: EXPLAIN_ENGINE_SCHEMA.to_owned(),
            capability: capability.to_owned(),
            projects,
        }
    }

    /// The JSON form, with a newline at the end.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }
}

/// The JSON Schema of the report, committed at `schema/codebase-explain-engine-1.json`.
#[must_use]
pub fn explain_engine_json_schema() -> String {
    let schema = schemars::schema_for!(EngineExplanation);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
