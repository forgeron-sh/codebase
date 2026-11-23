//! The workspace model and its JSON form, `codebase-workspace/1` (design/03 section 1).
//!
//! Every list is sorted and nothing depends on the machine or the clock, so the JSON is
//! byte-identical on every operating system for the same repository.

use codebase_contract::Severity;
use schemars::JsonSchema;
use serde::Serialize;

/// The value of the `schema` field of the JSON form.
pub const SCHEMA: &str = "codebase-workspace/1";

/// The model of a repository: its projects, the edges between them, and notices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase workspace, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-workspace-1.json")
)]
pub struct Workspace {
    /// Always `codebase-workspace/1`.
    #[schemars(extend("const" = "codebase-workspace/1"))]
    pub schema: String,
    /// Sorted by id.
    pub projects: Vec<Project>,
    /// Sorted by from, to, scope, source.
    pub edges: Vec<Edge>,
    /// Facts worth knowing, sorted by project then code.
    pub notices: Vec<Notice>,
}

/// A project: a directory with a manifest (or a native workspace taken as one project).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Project {
    /// The path of the project relative to the root of the repository, `.` for the root.
    pub id: String,
    /// Other names of the project: `npm:@scope/name`, `cargo:name`.
    pub aliases: Vec<String>,
    /// The kind the project matches, by the globs of the contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The tags of the kind and of the project's override.
    pub tags: Vec<String>,
    /// `typescript`, `javascript`, `rust`.
    pub languages: Vec<String>,
    /// The manifests the project is read from.
    pub manifests: Vec<ManifestRef>,
    /// The packages of a native workspace taken as one project (empty otherwise).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
}

/// A manifest file of a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ManifestRef {
    /// `npm` or `cargo`.
    pub ecosystem: String,
    pub path: String,
}

/// A package inside a project that is a whole native workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Member {
    pub name: String,
    pub path: String,
}

/// How an edge matters: what the dependent needs the dependency for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Needed to run: `dependencies`, `peerDependencies`, `optionalDependencies`.
    Runtime,
    /// Needed to develop and test: `devDependencies`, `[dev-dependencies]`.
    Dev,
    /// Needed to build: `[build-dependencies]`.
    Build,
}

impl Scope {
    /// The name used in the JSON form; also the sort key.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Dev => "dev",
            Self::Build => "build",
        }
    }
}

/// Where an edge comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum EdgeSource {
    /// A native manifest, at a line.
    Manifest { path: String, line: u32 },
    /// `depends_on` in the contract, at a line when the text of the contract is known.
    Declared {
        path: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
    },
}

impl EdgeSource {
    fn key(&self) -> (&str, u32) {
        match self {
            Self::Manifest { path, line } => (path, *line),
            Self::Declared { path, line } => (path, line.unwrap_or(0)),
        }
    }
}

/// A dependency of one project on another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Edge {
    /// The id of the dependent project.
    pub from: String,
    /// The id of the project depended on.
    pub to: String,
    pub scope: Scope,
    /// The requirement as written in the manifest (`workspace:*`, `^1.2`, `0.3.0`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_req: Option<String>,
    /// The ecosystem of the manifest; absent for an edge declared in the contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecosystem: Option<String>,
    pub source: EdgeSource,
}

impl Edge {
    /// The total order of the output.
    pub(crate) fn order(&self) -> impl Ord + '_ {
        let (path, line) = self.source.key();
        (
            self.from.as_str(),
            self.to.as_str(),
            self.scope.as_str(),
            path,
            line,
            self.version_req.as_deref(),
        )
    }
}

/// A fact about the repository that is not an error.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Notice {
    pub severity: Severity,
    /// `CBK-0202`: unclassified project.
    pub code: String,
    pub project: String,
    pub message: String,
}

impl Workspace {
    /// The JSON form: two-space indentation, a final newline, keys in the order of the
    /// types. The same text on every operating system.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }
}

/// The JSON Schema (2020-12) of [`Workspace::to_json`], with a final newline. It is
/// committed at `schema/codebase-workspace-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Workspace);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
