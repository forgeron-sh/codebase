//! The typed contract: `codebase.toml`, schema 1 (design/02 section 3).
//!
//! Every table refuses unknown keys. Fields that are lists or tables default to empty so a
//! contract only states what it needs. The same types are exported as JSON Schema.

use std::collections::BTreeMap;
use std::fmt;

use schemars::JsonSchema;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

/// The schema versions this version of the crate reads.
pub const SUPPORTED_SCHEMAS: &[u32] = &[1];

/// The contract of a repository.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "codebase.toml, schema 1")]
pub struct Contract {
    /// The schema version of this file. Required.
    #[schemars(range(min = 1, max = 1))]
    pub schema: u32,
    /// Repository name used in reports; defaults to the git remote's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Org policy and layers: `gh:<owner>/<repo>[//<subdir>]@<ref>`, `git:<url>[//<subdir>]@<ref>` or `path:<dir>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<String>,
    /// One of the shapes the extended layers define.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Keys an earlier layer fixes, as dotted paths (`env.mode`, `kinds.app.requires`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    /// Kinds of project, by glob.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, Kind>,
    /// Overrides for single projects, keyed by path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub project: BTreeMap<String, Project>,
    /// Rules on the edges between projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deps: Option<Deps>,
    /// Outbound licences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licences: Option<Licences>,
    /// Toolchain pins. Parsed and validated, not acted on yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolchain: Option<Toolchain>,
    /// The environment of tasks. Parsed and validated, not acted on yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Env>,
    /// Tasks, in Assay's vocabulary. Parsed and validated, not acted on yet.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<String, Task>,
    /// Named graphs of tasks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub workflows: BTreeMap<String, Workflow>,
    /// Ecosystem workspaces: `cargo`, `npm`, `go`, `python`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ecosystems: BTreeMap<String, Ecosystem>,
    /// Defaults of the policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    /// Rules, merged by `id`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rule: Vec<Rule>,
    /// Waivers: a rule switched off for a while, with an owner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiver: Vec<Waiver>,
    /// Git hooks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<Hooks>,
    /// Agent instruction files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Agents>,
    /// Continuous integration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci: Option<Ci>,
    /// The local task cache, for this repository (DEC-0066): `enabled = false` turns it off;
    /// nothing here turns it on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheSettings>,
    /// The engine and the settings of each capability (DEC-0071, DEC-0072), by capability name.
    /// Capabilities are defined by the layers (`capabilities/<name>.toml`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capabilities: BTreeMap<String, CapabilityChoice>,
}

/// `prefer`: how to choose when several engines fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Prefer {
    Fast,
    Thorough,
}

/// `[capabilities.<name>]` of the repository or of a kind: which engine provides the capability
/// and with which settings (DEC-0071, DEC-0072).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapabilityChoice {
    /// The name of an engine, or `recommended` (the engine the capability file recommends). A
    /// list is refused for now: one engine per capability (CBK-0654).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<OneOrMany>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer: Option<Prefer>,
    /// Common settings, in the vocabulary of the capability.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
    /// The engine's own settings, passed through untouched.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub native: BTreeMap<String, serde_json::Value>,
    /// A file of the engine's own configuration, passed through untouched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_file: Option<String>,
    /// A locked capability cannot be overridden by a later layer (DEC-0016).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
}

/// `[project."x".capabilities.<name>]`: the same as [`CapabilityChoice`] for one project, and
/// the waiver of DEC-0017: `waive`, `expires` and `owner` come together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectCapability {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<OneOrMany>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer: Option<Prefer>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub native: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_file: Option<String>,
    /// Why the project does not have the capability. Needs `expires` and `owner`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waive: Option<String>,
    /// `YYYY-MM-DD`, at most the policy's longest waiver from today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    /// Who answers for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// `[cache]`: a repository may turn the local task cache off, never on (DEC-0066).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CacheSettings {
    /// `false` turns the cache off for every run of this repository; `true` is refused
    /// (CBK-0613): the cache is the machine's, on by default and turned off by its user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// A role of project, found by glob.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Globs of the project roots. A path matches at most one kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// Files every project of this kind has; `?` marks an optional one, `!x` removes `x`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Default licence (SPDX expression) of this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The project must not be a member of the native workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_workspace: Option<bool>,
    /// Capabilities every project of this kind must have (DEC-0071).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_capabilities: Vec<String>,
    /// The engine and settings of a capability for this kind.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capabilities: BTreeMap<String, CapabilityChoice>,
}

/// An override for one project (or a glob of projects).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Adds to the tags of the kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    /// Cross-ecosystem edges no manifest can state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<String, Task>,
    /// The engine, the settings and the waivers of capabilities for this project.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capabilities: BTreeMap<String, ProjectCapability>,
}

/// Rules on project edges.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deps {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rule: Vec<DepsRule>,
}

/// A rule on project edges: exactly one of `deny` and `allow_only`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DepsRule {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_only: Option<Edge>,
    /// Edges that `deny` does not report: exceptions to the rule. Only with `deny`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    /// A warning before this date (`YYYY-MM-DD`), an error from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub becomes_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// A locked rule cannot be overridden or waived by a later layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
}

/// The two ends of an edge, as selectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: OneOrMany,
    pub to: OneOrMany,
}

/// Outbound licences.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Licences {
    /// SPDX expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The text expected at each licence root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, rename = "override", skip_serializing_if = "Vec::is_empty")]
    pub r#override: Vec<LicenceOverride>,
    /// Inbound (third-party) licence checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<LicenceDependencies>,
}

/// A licence for some folders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LicenceOverride {
    pub paths: Vec<String>,
    pub licence: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
}

/// Who checks third-party licences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LicenceDependencies {
    /// A task, as `task:<name>`.
    pub delegate: String,
}

/// Toolchain pins. Values are exact versions; ranges are refused.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Toolchain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<ToolchainEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bun: Option<ToolchainEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rust: Option<ToolchainEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go: Option<ToolchainEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python: Option<ToolchainEntry>,
    /// Standalone binaries described as data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, ToolchainEntry>,
    /// The platforms the lock records for `tools`, by platform id (`darwin-arm64`,
    /// `linux-x64-gnu`, `windows-x64`...). Without it: `darwin-arm64`, `darwin-x64`,
    /// `linux-x64-gnu`, `linux-arm64-gnu` and `windows-x64`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
}

/// An exact version, or a table saying where to read or install it.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ToolchainEntry {
    Version(String),
    Spec(ToolSpec),
}

/// The table form of a toolchain entry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolSpec {
    /// Read the pin from a native file, never duplicated (`rust-toolchain.toml`, `go.mod`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl<'de> Deserialize<'de> for ToolchainEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EntryVisitor;
        impl<'de> Visitor<'de> for EntryVisitor {
            type Value = ToolchainEntry;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an exact version string or a table")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(ToolchainEntry::Version(value.to_owned()))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                ToolSpec::deserialize(MapAccessDeserializer::new(map)).map(ToolchainEntry::Spec)
            }
        }
        deserializer.deserialize_any(EntryVisitor)
    }
}

/// One selector or a list of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    /// The selectors, one by one.
    #[must_use]
    pub fn to_vec(&self) -> Vec<&str> {
        match self {
            Self::One(one) => vec![one.as_str()],
            Self::Many(many) => many.iter().map(String::as_str).collect(),
        }
    }
}

impl<'de> Deserialize<'de> for OneOrMany {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ListVisitor;
        impl<'de> Visitor<'de> for ListVisitor {
            type Value = OneOrMany;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string or an array of strings")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(OneOrMany::One(value.to_owned()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(OneOrMany::Many(items))
            }
        }
        deserializer.deserialize_any(ListVisitor)
    }
}

/// How the environment of a task is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum EnvMode {
    /// Only what is passed or hashed. The default.
    Strict,
    /// Everything; must be justified in a waiver.
    Loose,
}

/// The environment of tasks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Env {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<EnvMode>,
    /// Passed, not hashed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pass: Vec<String>,
    /// Passed and part of every task key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hashed: Vec<String>,
    /// Environment files; never `.env`, secrets are never inputs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// Whether a task may use the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    None,
    Any,
}

/// A task, in Assay's vocabulary (DEC-0008).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Task {
    /// Selector of the projects that inherit it: `kind:`, `lang:`, `tag:`, `path:`.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub r#for: Option<String>,
    /// Command line, run by Codebase's own parser. Exclusive with `script`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// A real shell script. Exclusive with `run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// Test reports read after each attempt (MIS-0041): `junit:<glob>`, the glob relative to
    /// the project. Not an input or an output of the task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Env>,
    /// A duration: `30s`, `5m`, `1h`, `500ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<Network>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persistent: Option<bool>,
    /// When a persistent task is ready (DEC-0080): a table of probes. Only on a persistent
    /// task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_when: Option<ReadyWhen>,
    /// The task owns the terminal (DEC-0080).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<bool>,
    /// The variant a git hook runs on the staged files (MIS-0094, DEC-0067): the task then runs
    /// once per project with `{files}`, the staged paths that match `glob`, on a snapshot of
    /// the index. A task with no variant runs whole-project in a hook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged: Option<StagedVariant>,
}

/// `staged = { glob = "**/*.rs", run = "rustfmt --check {files}" }` of a task (MIS-0094).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StagedVariant {
    /// The staged files the variant is for, relative to the project: `**/*.rs`.
    pub glob: String,
    /// A command line, for Codebase's own parser, with `{files}` as one argument position: it
    /// is replaced by one argument per matching path, never by a shell string.
    pub run: String,
}

/// How long a persistent task has to be ready when `ready_when.timeout` is absent.
pub const READY_TIMEOUT_DEFAULT: &str = "60s";

/// The longest `ready_when.timeout`, in milliseconds (`1h`).
pub const READY_TIMEOUT_MAX_MS: u64 = 3_600_000;

/// When a persistent task is ready (DEC-0080): every probe given must hold.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadyWhen {
    /// A TCP port, 1 to 65535, that accepts a connection on `127.0.0.1` or `::1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 65535))]
    pub port: Option<u32>,
    /// A text that appears in a line of the task's output: a literal substring, not a pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub log: Option<String>,
    /// An `http://` URL that answers with a status below 400. No TLS, no user information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = "^http://[^/@?#]+"))]
    pub http: Option<String>,
    /// A duration, `60s` when absent, at most `1h`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
}

/// What is wrong with one key of a `ready_when`: the key, what, and the fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyProblem {
    /// The key of the table at fault, or `ready_when` for the table as a whole.
    pub key: &'static str,
    pub what: String,
    pub fix: String,
}

impl ReadyWhen {
    /// The problems of the shape of the table (DEC-0080): no probe, a port out of 1 to 65535,
    /// an empty `log`, an `http` that is not `http://host...` or has user information, a
    /// `timeout` that is not a duration or is over `1h`. Empty when it is valid.
    #[must_use]
    pub fn problems(&self) -> Vec<ReadyProblem> {
        let mut out = Vec::new();
        if self.port.is_none() && self.log.is_none() && self.http.is_none() {
            out.push(ReadyProblem {
                key: "ready_when",
                what: "`ready_when` has none of `port`, `log` and `http`".to_owned(),
                fix: "give at least one probe, such as `ready_when = { port = 3000 }`".to_owned(),
            });
        }
        if let Some(port) = self.port
            && !(1..=65535).contains(&port)
        {
            out.push(ReadyProblem {
                key: "port",
                what: format!("`{port}` is not a port for `ready_when.port`; ports are 1 to 65535"),
                fix: "write a TCP port from 1 to 65535".to_owned(),
            });
        }
        if self.log.as_deref() == Some("") {
            out.push(ReadyProblem {
                key: "log",
                what: "`ready_when.log` is empty, and an empty text is in every line".to_owned(),
                fix: "write the text the task prints when it is ready, such as `listening on`"
                    .to_owned(),
            });
        }
        if let Some(url) = &self.http
            && let Some(why) = http_problem(url)
        {
            out.push(ReadyProblem {
                key: "http",
                what: format!("`{url}` is not valid for `ready_when.http`: {why}"),
                fix: "write an `http://host:port/path` URL with no user information; `https://` is not supported"
                    .to_owned(),
            });
        }
        if let Some(timeout) = &self.timeout {
            match duration_millis(timeout) {
                None => out.push(ReadyProblem {
                    key: "timeout",
                    what: format!("`{timeout}` is not a duration for `ready_when.timeout`"),
                    fix: "write a duration such as `500ms`, `30s`, `5m` or `1h`".to_owned(),
                }),
                Some(ms) if ms > READY_TIMEOUT_MAX_MS => out.push(ReadyProblem {
                    key: "timeout",
                    what: format!("`{timeout}` is over the `1h` that `ready_when.timeout` allows"),
                    fix: "write a duration of at most `1h`".to_owned(),
                }),
                Some(_) => {}
            }
        }
        out
    }
}

/// A duration such as `500ms`, `30s`, `5m`, `1h`, in milliseconds; `None` when it is not one.
#[must_use]
pub fn duration_millis(text: &str) -> Option<u64> {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let number: u64 = text.get(..digits)?.parse().ok()?;
    let unit = match text.get(digits..)? {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    number.checked_mul(unit)
}

/// Why `url` is not `http://host...` with no user information, if it is not.
fn http_problem(url: &str) -> Option<&'static str> {
    let Some(rest) = url.strip_prefix("http://") else {
        return Some("it does not start with `http://`");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Some("it has user information (`user@`), which is never written in a contract");
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    if host.is_empty() {
        return Some("it has no host");
    }
    None
}

/// What the scheduler needs to place a task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resources {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

/// A named graph of tasks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepEntry>,
}

/// A step of a workflow (DEC-0057): a string, a target of `codebase plan` or a built-in step
/// (its id is its text), or a table with an `id`, `targets` and `needs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum StepEntry {
    /// `"fmt"`, `"app#test"`, `"codebase:check"`.
    Text(String),
    /// `{ id = "gate", targets = [], needs = ["fmt"] }`.
    Table(StepTable),
}

/// A step written as a table (DEC-0057), with the `matrix` and `when` of DEC-0058.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepTable {
    /// 1 to 64 characters: ASCII letters, digits, `-`, `_` and `.`, starting with a letter or
    /// a digit. Unique in the workflow.
    pub id: String,
    /// The targets of the step, each read as `codebase plan` reads a target, or a built-in
    /// step. Absent means the id; an empty list makes the step a gate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<String>>,
    /// The ids of the steps of the workflow that must succeed before any task of this step
    /// starts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// Expands the step into instances (DEC-0058): at most 4 axes, each a name of 1 to 32
    /// lowercase ASCII letters, digits and `_` starting with a letter. `project` is a selector,
    /// `platform` a list of platform ids, any other axis a list of 1 to 64 distinct strings.
    /// Not on a gate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "matrix_schema")]
    pub matrix: Option<BTreeMap<String, serde_json::Value>>,
    /// A CEL expression over `env` (declared names only), `ci`, `git`, `platform`, `workflow`,
    /// `matrix` and `affected`, evaluated once per instance before any task starts; false skips
    /// the instance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// A step of a git hook only (MIS-0094): `staged` (a task with a `staged` variant runs once
    /// per project on the staged files, on a snapshot of the index), `project` (the whole
    /// project, on the working tree) or `all`. Absent: `project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "scope_schema")]
    pub scope: Option<String>,
    /// A step of a git hook only (MIS-0094): `restage`, the files the step fixed are added to
    /// the index when they have no unstaged change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "fix_schema")]
    pub fix: Option<String>,
}

/// The values of `scope`.
pub const SCOPES: [&str; 3] = ["staged", "project", "all"];
/// The values of `fix`.
pub const FIXES: [&str; 1] = ["restage"];

fn scope_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "type": "string", "enum": ["staged", "project", "all"] })
}

fn fix_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "type": "string", "enum": ["restage"] })
}

/// The JSON Schema of a `matrix`: an object of at most 4 axes.
fn matrix_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "maxProperties": 4,
        "propertyNames": { "pattern": "^[a-z][a-z0-9_]{0,31}$" },
        "properties": {
            "project": { "type": "string", "minLength": 1 },
            "platform": {
                "type": "array",
                "items": { "type": "string" },
                "minItems": 1,
                "maxItems": 64,
                "uniqueItems": true
            }
        },
        "additionalProperties": {
            "type": "array",
            "items": { "type": "string", "pattern": "^[A-Za-z0-9._/-]{1,64}$" },
            "minItems": 1,
            "maxItems": 64,
            "uniqueItems": true
        }
    })
}

impl StepEntry {
    /// The id of the step: the text of a string, the `id` of a table.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Table(table) => &table.id,
        }
    }

    /// The targets of the step as written: the text of a string, the `targets` of a table or,
    /// when it has none, its id.
    #[must_use]
    pub fn targets(&self) -> Vec<&str> {
        match self {
            Self::Text(text) => vec![text.as_str()],
            Self::Table(table) => match &table.targets {
                Some(targets) => targets.iter().map(String::as_str).collect(),
                None => vec![table.id.as_str()],
            },
        }
    }

    /// The ids of the steps this one needs; none for a string.
    #[must_use]
    pub fn needs(&self) -> &[String] {
        match self {
            Self::Text(_) => &[],
            Self::Table(table) => &table.needs,
        }
    }

    /// Whether the step is a gate: a table with `targets = []`.
    #[must_use]
    pub fn is_gate(&self) -> bool {
        matches!(self, Self::Table(StepTable { targets: Some(targets), .. }) if targets.is_empty())
    }

    /// Whether the step is a string.
    #[must_use]
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text(_))
    }
}

impl From<&str> for StepEntry {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl<'de> Deserialize<'de> for StepEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entry;
        impl<'de> Visitor<'de> for Entry {
            type Value = StepEntry;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a step: a string, or a table with `id`, `targets` and `needs`")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<StepEntry, E> {
                Ok(StepEntry::Text(value.to_owned()))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<StepEntry, A::Error> {
                StepTable::deserialize(MapAccessDeserializer::new(map)).map(StepEntry::Table)
            }
        }
        deserializer.deserialize_any(Entry)
    }
}

/// How exact the versions in native manifests must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ExactVersions {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "apps-only")]
    AppsOnly,
    #[serde(rename = "none")]
    None,
}

/// One project per workspace, or one per member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum EcosystemProjects {
    Workspace,
    Members,
}

/// A native workspace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ecosystem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<String>,
    /// Files the members are read from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_versions: Option<ExactVersions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projects: Option<EcosystemProjects>,
}

/// How serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// What to do with a project that matches no kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Classify {
    /// A warning (the default).
    Warn,
    /// An error: every project must have a kind.
    All,
}

/// Defaults of the policy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity_default: Option<Severity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classify: Option<Classify>,
    /// The longest a waiver may last, in days. Defaults to 90 (DEC-0017).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiver_max_days: Option<u32>,
    /// Defaults of the policy on tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<PolicyTools>,
}

/// The policy on the tools of `[toolchain.tools]`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyTools {
    /// Whether an entry of the lock may rest on trust on first use alone. Defaults to `true`.
    /// The strictest value wins across layers: `false` beats `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_tofu: Option<bool>,
}

impl Contract {
    /// Whether the lock may hold a tool verified by trust on first use alone
    /// (`[policy.tools] allow_tofu`, `true` when unset).
    #[must_use]
    pub fn allow_tofu(&self) -> bool {
        self.explicit_allow_tofu().unwrap_or(true)
    }

    /// `[policy.tools] allow_tofu` as written, when it is.
    pub(crate) fn explicit_allow_tofu(&self) -> Option<bool> {
        self.policy
            .as_ref()
            .and_then(|policy| policy.tools.as_ref())
            .and_then(|tools| tools.allow_tofu)
    }
}

/// A rule: exactly one of the level-1 primitives (`requires`, `forbids`, `require_mention`,
/// `file_contains`, `file_matches`, `max_size`, `forbids_content`, `json_path`, `toml_path`,
/// `codeowners`, `commit_msg`), `expr` and `delegate`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    /// Selector of the projects the rule applies to.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub r#for: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// How to fix a violation; may use `{{ project.path }}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// A locked rule cannot be overridden or waived by a later layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Overrides the longest waiver, in days, for this rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiver_max_days: Option<u32>,
    /// A warning before this date (`YYYY-MM-DD`), an error from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub becomes_error: Option<String>,
    /// Level 1, declarative. File globs each selected project must have, relative to the
    /// project (`/x` is relative to the root of the repository); a trailing `?` is optional.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Level 1. File globs no selected project may have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbids: Vec<String>,
    /// Level 1. A file of the repository mentions each selected project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_mention: Option<RequireMention>,
    /// Level 1. A file of the project contains a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_contains: Option<FileContains>,
    /// Level 1. A file of the project matches a regular expression, from its first to its
    /// last character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_matches: Option<FileMatches>,
    /// Level 1. A file of the selected projects is over a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<MaxSize>,
    /// Level 1. A file of the selected projects has a text that matches an expression anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbids_content: Option<ForbidsContent>,
    /// Level 1. A value of a JSON file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_path: Option<PathCheck>,
    /// Level 1. A value of a TOML file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toml_path: Option<PathCheck>,
    /// Level 1. A CODEOWNERS entry covers each selected project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codeowners: Option<Codeowners>,
    /// Level 1. The commit message is a Conventional Commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_msg: Option<CommitMsg>,
    /// Level 2, a CEL expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// An external tool owns the rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegate: Option<Delegate>,
}

/// A file must mention a property of each project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequireMention {
    pub file: String,
    pub of: String,
}

/// A file of the project must contain a text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileContains {
    /// Relative to the project; `/x` is relative to the root of the repository.
    pub file: String,
    pub text: String,
}

/// A file of the project must match a regular expression entirely.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileMatches {
    /// Relative to the project; `/x` is relative to the root of the repository.
    pub file: String,
    /// A regular expression (Rust `regex` syntax).
    pub pattern: String,
}

/// A file must not be over a size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaxSize {
    /// The largest size of a file, in bytes: a file of exactly this size is accepted.
    pub bytes: u64,
    /// Which files are measured, relative to the project (`/x` is relative to the root of the
    /// repository). A glob that starts with `!` leaves out the files it matches. Without a
    /// glob that does not start with `!`, every file of the project is measured.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

/// What `forbids_content` reports: one finding for each file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ForbidsPer {
    /// A finding for each file that has a match, at the line of the first one.
    #[default]
    File,
}

/// A file must not have a text that matches a regular expression anywhere in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForbidsContent {
    /// A regular expression (Rust `regex` syntax) that may match anywhere in the file, not
    /// from its first to its last character. `^` and `$` are the ends of the file unless the
    /// expression starts with `(?m)`.
    pub regex: String,
    /// Which files are read, relative to the project (`/x` is relative to the root of the
    /// repository). A glob that starts with `!` leaves out the files it matches. Without a
    /// glob that does not start with `!`, every file of the project is read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// One finding for each file (the only value).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per: Option<ForbidsPer>,
}

/// A value an expected JSON or TOML value is compared with.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Scalar {
    Bool(bool),
    Integer(i64),
    String(String),
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ScalarVisitor;
        impl Visitor<'_> for ScalarVisitor {
            type Value = Scalar;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string, an integer or a boolean")
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(Scalar::Bool(value))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Scalar::Integer(value))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                i64::try_from(value)
                    .map(Scalar::Integer)
                    .map_err(|_| E::custom("the integer is too large"))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(Scalar::String(value.to_owned()))
            }
        }
        deserializer.deserialize_any(ScalarVisitor)
    }
}

/// A value at a path of a JSON or TOML file: exactly one of `equals`, `matches`, `exists`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathCheck {
    /// Relative to the project; `/x` is relative to the root of the repository.
    pub file: String,
    /// Keys separated by dots; a number picks an item of an array (`workspaces.0`).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<Scalar>,
    /// A regular expression the whole value must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matches: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exists: Option<bool>,
}

/// Every selected project has an owner in CODEOWNERS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Codeowners {
    /// Must be `true`.
    pub covers: bool,
    /// Where the file is; default `.github/CODEOWNERS`, `CODEOWNERS`, `docs/CODEOWNERS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// Conventional Commits (conventionalcommits.org), with a few settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitMsg {
    /// The allowed types; default `feat fix docs style refactor perf test build ci chore revert`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// `"projects"` (a project path or its last segment) or a list of scopes; any scope
    /// when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes: Option<OneOrMany>,
    /// The longest first line; default 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_max: Option<u32>,
}

/// A rule owned by a task.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delegate {
    pub task: String,
    /// The task that proves the delegated rule fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selftest: Option<String>,
    /// How the output of the task becomes findings: `exit-code` (the default), `sarif` or
    /// `json:<tool>` (`json:depcruise`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse: Option<String>,
}

/// `rule`, `expires` and `owner` are optional for serde, so that a waiver without them is
/// reported as `CBK-0110` with its position; the JSON Schema states them as required.
fn require_waiver_keys(schema: &mut schemars::Schema) {
    if let Some(object) = schema.as_object_mut() {
        object.insert(
            "required".to_owned(),
            serde_json::json!(["expires", "owner", "rule"]),
        );
    }
}

/// A rule switched off for a while. `rule`, `expires` and `owner` are required.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = require_waiver_keys)]
pub struct Waiver {
    /// The id of the rule.
    #[schemars(required)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// A project path; all projects when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// `YYYY-MM-DD`. The waiver lasts at most 90 days from here (or from today) unless the policy allows more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// `YYYY-MM-DD`.
    #[schemars(required)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    /// Who answers for it.
    #[schemars(required)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// Git hooks (DEC-0067, MIS-0090, MIS-0094): each event is a list of steps, or a table with
/// `steps`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hooks {
    /// Steps of the `pre-commit` hook. Absent or empty: `codebase:check`.
    #[serde(
        default,
        rename = "pre-commit",
        skip_serializing_if = "HookSpec::is_empty"
    )]
    pub pre_commit: HookSpec,
    /// Steps of the `commit-msg` hook. Absent or empty: `codebase:commit-msg`.
    #[serde(
        default,
        rename = "commit-msg",
        skip_serializing_if = "HookSpec::is_empty"
    )]
    pub commit_msg: HookSpec,
    /// Not read before MIS-0095: the entries are kept as they are written.
    #[serde(default, rename = "pre-push", skip_serializing_if = "Vec::is_empty")]
    pub pre_push: Vec<String>,
    /// What the dispatcher does when it finds no `codebase`: `warn` (pass, the default) or
    /// `fail`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_missing: Option<OnMissing>,
}

/// One event of `[hooks]`: the list form of MIS-0090 (`["codebase:check"]`), which is `steps`
/// with nothing else set, or the table form `{ steps = [...], strict_index = true }`.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum HookSpec {
    /// `["codebase:check", "fmt"]`: strings, each a built-in step or a task or workflow.
    List(Vec<String>),
    /// `{ steps = [...] }`.
    Table(HookTable),
}

impl Default for HookSpec {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl HookSpec {
    /// No step written (the event has its default step).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::List(list) => list.is_empty(),
            Self::Table(table) => table.steps.is_empty() && table.strict_index.is_none(),
        }
    }

    /// The steps as written, the strings of the list form as text steps.
    #[must_use]
    pub fn steps(&self) -> Vec<StepEntry> {
        match self {
            Self::List(list) => list.iter().cloned().map(StepEntry::Text).collect(),
            Self::Table(table) => table.steps.clone(),
        }
    }

    /// `strict_index = true`: whole-project steps run on a snapshot of the whole index.
    #[must_use]
    pub fn strict_index(&self) -> bool {
        matches!(
            self,
            Self::Table(HookTable {
                strict_index: Some(true),
                ..
            })
        )
    }
}

impl<'de> Deserialize<'de> for HookSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Spec;
        impl<'de> Visitor<'de> for Spec {
            type Value = HookSpec;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of steps, or a table with `steps`")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<HookSpec, A::Error> {
                let mut list = Vec::new();
                while let Some(entry) = seq.next_element::<String>()? {
                    list.push(entry);
                }
                Ok(HookSpec::List(list))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<HookSpec, A::Error> {
                HookTable::deserialize(MapAccessDeserializer::new(map)).map(HookSpec::Table)
            }
        }
        deserializer.deserialize_any(Spec)
    }
}

/// `[hooks.pre-commit] steps = [...]` (MIS-0094).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HookTable {
    /// The steps of a workflow (strings and tables, `needs`, `matrix`, `when`), plus `scope`
    /// and `fix`. Empty: the default step of the event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepEntry>,
    /// `pre-commit` only: whole-project steps also run on a snapshot of the whole index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict_index: Option<bool>,
}

/// What a git hook does when `codebase` is not installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OnMissing {
    /// One line on standard error, the hook passes.
    #[default]
    Warn,
    /// One line on standard error, the hook fails.
    Fail,
}

impl OnMissing {
    /// The word written in the contract and in the dispatcher.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// The git events `codebase hook run` serves in MIS-0090.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    PreCommit,
    CommitMsg,
}

impl HookEvent {
    /// Both events, in the order `hooks status` lists them.
    pub const ALL: [Self; 2] = [Self::CommitMsg, Self::PreCommit];

    /// The event named `name`; `pre-push` is not one before MIS-0095.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|event| event.name() == name)
    }

    /// The name of the git hook.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::PreCommit => "pre-commit",
            Self::CommitMsg => "commit-msg",
        }
    }
}

/// A built-in step of a hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookStep {
    /// `codebase:check`: `codebase check --staged`.
    Check,
    /// `codebase:commit-msg`: `codebase commit-msg FILE`.
    CommitMsg,
}

impl HookStep {
    /// The built-in steps, as written in the contract.
    pub const NAMES: [&'static str; 2] = ["codebase:check", "codebase:commit-msg"];

    /// The step written `text`, when it is one.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        match text {
            "codebase:check" => Some(Self::Check),
            "codebase:commit-msg" => Some(Self::CommitMsg),
            _ => None,
        }
    }

    /// Whether the step can run in `event`: the commit message exists only in `commit-msg`.
    #[must_use]
    pub fn fits(self, event: HookEvent) -> bool {
        match self {
            Self::Check => true,
            Self::CommitMsg => event == HookEvent::CommitMsg,
        }
    }
}

impl Hooks {
    /// The spec of `event`, `pre-push` aside.
    #[must_use]
    pub fn spec(&self, event: HookEvent) -> &HookSpec {
        match event {
            HookEvent::PreCommit => &self.pre_commit,
            HookEvent::CommitMsg => &self.commit_msg,
        }
    }
}

/// One step of a hook as it runs: a built-in step, or a step of the workflow of the hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookEntry {
    /// `codebase:check` or `codebase:commit-msg`.
    Builtin(HookStep),
    /// A task or workflow, as a step of a workflow.
    Step(StepEntry),
}

/// The entries of `event`, in the order written. An event the contract does not list (or lists
/// empty) has the one built-in step that fits it. An entry that is a built-in step that does
/// not fit the event (a contract error) is left out.
#[must_use]
pub fn hook_entries(hooks: Option<&Hooks>, event: HookEvent) -> Vec<HookEntry> {
    let written: Vec<HookEntry> = hooks
        .map(|hooks| hooks.spec(event).steps())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| match &entry {
            StepEntry::Text(text) => match HookStep::of(text) {
                Some(step) if step.fits(event) => Some(HookEntry::Builtin(step)),
                Some(_) => None,
                None => Some(HookEntry::Step(entry)),
            },
            StepEntry::Table(_) => Some(HookEntry::Step(entry)),
        })
        .collect();
    if !written.is_empty() {
        return written;
    }
    vec![HookEntry::Builtin(match event {
        HookEvent::PreCommit => HookStep::Check,
        HookEvent::CommitMsg => HookStep::CommitMsg,
    })]
}

/// The built-in steps of `event`, as the contract says (the other entries are left out). An
/// event with none has the one step that fits it: `codebase:check` for `pre-commit`,
/// `codebase:commit-msg` for `commit-msg`.
#[must_use]
pub fn hook_steps(hooks: Option<&Hooks>, event: HookEvent) -> Vec<HookStep> {
    let written: Vec<HookStep> = hook_entries(hooks, event)
        .into_iter()
        .filter_map(|entry| match entry {
            HookEntry::Builtin(step) => Some(step),
            HookEntry::Step(_) => None,
        })
        .collect();
    if !written.is_empty() {
        return written;
    }
    vec![match event {
        HookEvent::PreCommit => HookStep::Check,
        HookEvent::CommitMsg => HookStep::CommitMsg,
    }]
}

/// The `on_missing` policy of the contract, `warn` when it says nothing.
#[must_use]
pub fn hook_on_missing(hooks: Option<&Hooks>) -> OnMissing {
    hooks.and_then(|hooks| hooks.on_missing).unwrap_or_default()
}

/// Agent instruction files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Agents {
    /// The single source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// Files that contain `@<instructions>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// Continuous integration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ci {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The job name that gates merges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_check: Option<String>,
}
