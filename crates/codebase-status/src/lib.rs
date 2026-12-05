//! The status report of one repository, `codebase-status/1` (design/09 section 2, MIS-0062).
//!
//! This crate does no input and no output: it holds the model, its JSON form, its JSON Schema
//! and its text form, each a pure function of the report, and the small pure helpers the
//! command needs to fill the model (counting findings, listing waivers, reading a remote URL).
//! The report is deterministic: the same repository state gives byte-identical JSON. It holds
//! counts and names, never a file content, a finding message, a path beyond a project id, a
//! waiver reason or a person other than a waiver owner.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

mod helpers;
mod text;

pub use helpers::{
    FindingInput, ProjectInput, Remote, WaiverInput, ci_run_url, parse_remote, projects,
    rfc3339_utc, tally, waivers,
};

/// The value of the `schema` field of the JSON form.
pub const STATUS_SCHEMA: &str = "codebase-status/1";

/// The code of `codebase status` when `codebase.toml` is missing: not a repository of Codebase
/// (exit 2). Described in `docs/status.md`.
pub const NOT_ENROLLED: &str = "CBK-0707";
/// The code of `codebase status` when `git` is missing or the directory is no git repository
/// (exit 4). Described in `docs/status.md`.
pub const ENVIRONMENT: &str = "CBK-0708";

/// The forge a repository is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Github,
    /// The origin is no GitHub remote, or there is none.
    Unknown,
}

/// Who and where the repository is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Repo {
    pub forge: Forge,
    /// From `GITHUB_REPOSITORY`, else from the `origin` remote; absent when neither tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `GITHUB_REPOSITORY_ID`, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// From `refs/remotes/origin/HEAD`, when it exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// The full id of `HEAD`.
    pub commit: String,
    /// The committer date of that commit, UTC, RFC 3339 (never the clock of the run).
    pub at: String,
}

/// The binary that wrote the report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CodebaseInfo {
    /// The version of the binary.
    pub version: String,
    /// The schema number of the contract (`codebase.toml`) it reads.
    pub schema: u32,
}

/// How far behind its latest version a layer is, with `--latest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Behind {
    /// A minor or patch update (or a changed tree with the same version) is available.
    pub minor: bool,
    /// A breaking update is available.
    pub major: bool,
}

/// One layer of `codebase.lock`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct LayerEntry {
    /// The source as the lock records it.
    pub source: String,
    pub version: String,
    /// The commit of the tag; git sources only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub tree: String,
    /// The latest version of the layer; only with `--latest`, and when it could be reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    /// Only with `--latest`, and when the layer could be reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behind: Option<Behind>,
}

/// Whether the repository conforms to its contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// No error finding (warnings are allowed).
    Conform,
    /// At least one error finding.
    Nonconform,
    /// The contract or the lock cannot be loaded.
    Error,
}

/// The result of `codebase check` (without the strict mode and the delegate rules).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Conformance {
    pub status: Status,
    pub errors: usize,
    pub warnings: usize,
    pub rules_evaluated: usize,
    /// For `status = "error"`: why, as one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The severity of a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// How many findings one rule has, by severity and project: never their messages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct FindingCount {
    pub rule: String,
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub count: usize,
}

/// A waiver of the merged contract; its reason is not published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct WaiverEntry {
    pub rule: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// `YYYY-MM-DD`.
    pub expires: String,
    pub owner: String,
    /// Present, and true, only when the waiver has expired.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
}

/// A pinned toolchain or tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ToolchainEntry {
    pub name: String,
    pub version: String,
    /// A lock entry of this tool is trusted on first use.
    pub tofu: bool,
}

/// The projects of the workspace model, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Projects {
    pub count: usize,
    /// By kind, keys sorted; a project with no kind counts under `none`.
    pub by_kind: BTreeMap<String, usize>,
    /// By language, keys sorted; a project with no language counts under `none`.
    pub by_language: BTreeMap<String, usize>,
}

/// Where the report was made, when it was made by a CI run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Ci {
    /// Only when `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` and `GITHUB_RUN_ID` are all set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_url: Option<String>,
}

/// What `codebase status --json` prints: `codebase-status/1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase status, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-status-1.json")
)]
pub struct StatusReport {
    /// Always `codebase-status/1`.
    #[schemars(extend("const" = "codebase-status/1"))]
    pub schema: &'static str,
    pub repo: Repo,
    pub codebase: CodebaseInfo,
    /// One entry per layer of `codebase.lock`, in its order.
    pub layers: Vec<LayerEntry>,
    pub conformance: Conformance,
    /// By rule, severity and project.
    pub findings: Vec<FindingCount>,
    pub waivers: Vec<WaiverEntry>,
    /// By name.
    pub toolchains: Vec<ToolchainEntry>,
    pub projects: Projects,
    pub ci: Ci,
}

impl StatusReport {
    /// The JSON form: two-space indentation, keys in the order of the types, a final newline.
    /// The same text on every operating system.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// The text form, for a person.
    #[must_use]
    pub fn to_text(&self) -> String {
        text::render(self)
    }
}

/// The JSON Schema (2020-12) of [`StatusReport::to_json`], with a final newline. It is
/// committed at `schema/codebase-status-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(StatusReport);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
