//! The resolved task, the plan and its JSON form, `codebase-plan/1`, and the errors.
//!
//! Every list is in a stable order and nothing depends on the machine, so the JSON is
//! byte-identical on every operating system for the same repository.

use std::collections::BTreeMap;
use std::fmt;

use codebase_model::contract::{Env, Network, Resources};
use schemars::JsonSchema;
use serde::Serialize;

/// The value of the `schema` field of the JSON form.
pub const SCHEMA: &str = "codebase-plan/1";

/// Where the documentation of the codes will live, as for the contract's codes.
const DOCS_BASE: &str = "https://docs.codebase.invalid/e/";

/// Where a value was written: a file of the repository, or a file of a layer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Origin {
    /// `codebase.toml`, or the path of a contract fragment inside its layer.
    pub file: String,
    /// The layer, as `extends` names it; absent for the repository's own contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// The 1-based line of the key.
    pub line: u32,
}

/// `text` for a terminal: every control character (ESC, BEL, a newline...) written `\u{..}`,
/// so that a name or an entry of the repository can neither move the cursor, change colours
/// nor start a line of its own.
#[must_use]
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", escape(&self.file), self.line)?;
        if let Some(layer) = &self.layer {
            write!(f, " (layer {})", escape(layer))?;
        }
        Ok(())
    }
}

/// What a task runs, as the contract gives it: the text is not parsed and `{{ ... }}` is
/// not evaluated here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Command {
    /// A command line, for Codebase's own parser.
    Run(String),
    /// A shell script.
    Script(String),
}

/// A task of one project, with every field resolved (design/06 section 2).
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Task {
    /// `<project>#<name>`.
    pub id: String,
    /// The id of the project.
    pub project: String,
    /// The name of the task.
    pub name: String,
    pub command: Command,
    /// The directory the task runs in: the project's.
    pub cwd: String,
    /// As written, relative to the project; globs are not expanded here.
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    /// The ids of the tasks this one needs, sorted.
    pub needs: Vec<String>,
    /// The task's additions over `[env]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<Env>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<Network>,
    pub protected: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_when: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<bool>,
    /// The tables that define the task for this project: `[tasks.<name>]`, then
    /// `[project."x".tasks.<name>]`.
    pub defined: Vec<Origin>,
    /// For each field a contract states, where: the one that sets a scalar, every one that
    /// adds to a list or a table.
    pub provenance: BTreeMap<String, Vec<Origin>>,
    /// The steps of the workflows of the targets that select this task, sorted; absent when
    /// none does (a task of a target that is no workflow, or that only a `needs` brings).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflow_steps: Vec<WorkflowStep>,
}

/// One step of a workflow, `[workflows.<name>] steps = [...]`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct WorkflowStep {
    /// The name of the workflow.
    pub workflow: String,
    /// The 1-based position of the step in the workflow's `steps`.
    #[schemars(range(min = 1))]
    pub position: u32,
    /// The step as written.
    pub step: String,
}

/// A built-in step of a workflow: a command of Codebase itself, run as a task with no project
/// that needs nothing and that nothing needs. `codebase:check` runs `codebase check` at the
/// root of the repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Builtin {
    /// `codebase:<name>`.
    pub id: String,
    /// The steps that select it, sorted.
    pub workflow_steps: Vec<WorkflowStep>,
}

/// One edge of the graph: `from` needs `to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

/// The tasks a list of targets needs, in the order they can run.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase plan, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-plan-1.json")
)]
pub struct Plan {
    /// Always `codebase-plan/1`.
    #[schemars(extend("const" = "codebase-plan/1"))]
    pub schema: String,
    /// The targets as given.
    pub targets: Vec<String>,
    /// The tasks the targets select, and every task they need, each once, a task after every
    /// task it needs; ties by project, then name.
    pub tasks: Vec<Task>,
    /// Sorted by the position of `from`, then of `to`.
    pub edges: Vec<Edge>,
    /// The built-in steps of the workflows of the targets, sorted by id; absent when there is
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builtins: Vec<Builtin>,
}

impl Plan {
    /// The JSON form: two-space indentation, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// One line per built-in step, then one per task, in order, with what it needs.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for builtin in &self.builtins {
            out.push_str(&escape(&builtin.id));
            out.push('\n');
        }
        for task in &self.tasks {
            out.push_str(&escape(&task.id));
            if !task.needs.is_empty() {
                let needs: Vec<String> = task.needs.iter().map(|n| escape(n)).collect();
                out.push_str("  needs ");
                out.push_str(&needs.join(", "));
            }
            out.push('\n');
        }
        out
    }
}

/// The JSON Schema (2020-12) of [`Plan::to_json`], with a final newline. It is committed at
/// `schema/codebase-plan-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Plan);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

/// One step of a cycle: `task` needs `needs`, by the `needs` entry `entry` written at
/// `origin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CycleStep {
    pub task: String,
    pub needs: String,
    pub entry: String,
    pub origin: Option<Origin>,
}

/// An error of the plan, by the standard of DEC-0039: code, what, why, fix, docs, location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    /// One line, the subject first.
    pub what: String,
    pub why: String,
    pub fix: String,
    pub docs: String,
    /// Where the faulty value is written.
    pub origin: Option<Origin>,
    /// For a cycle, its path: one step per task.
    pub cycle: Vec<CycleStep>,
}

impl Error {
    pub(crate) fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
        origin: Option<Origin>,
    ) -> Self {
        Self {
            code,
            what: what.into(),
            why: why.into(),
            fix: fix.into(),
            docs: format!("{DOCS_BASE}{code}"),
            origin,
            cycle: Vec::new(),
        }
    }

    /// The text for a terminal.
    ///
    /// ```text
    /// error[CBK-0521]: tasks need each other in a cycle: a#build -> b#build -> a#build
    ///   --> codebase.toml:7
    ///    = cycle: a#build needs b#build (`b#build`, codebase.toml:7)
    ///    = cycle: b#build needs a#build (`^build`, codebase.toml:12)
    ///    = why: ...
    ///    = fix: ...
    ///    = docs: ...
    /// ```
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = format!("error[{}]: {}\n", self.code, escape(&self.what));
        if let Some(origin) = &self.origin {
            out.push_str(&format!("  --> {origin}\n"));
        }
        for step in &self.cycle {
            let at = step
                .origin
                .as_ref()
                .map_or_else(String::new, |origin| format!(", {origin}"));
            out.push_str(&format!(
                "   = cycle: {} needs {} (`{}`{at})\n",
                escape(&step.task),
                escape(&step.needs),
                escape(&step.entry)
            ));
        }
        out.push_str(&format!("   = why: {}\n", escape(&self.why)));
        out.push_str(&format!("   = fix: {}\n", escape(&self.fix)));
        out.push_str(&format!("   = docs: {}\n", self.docs));
        out
    }
}
