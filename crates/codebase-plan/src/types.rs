//! The resolved task, the plan and its JSON form, `codebase-plan/1`, and the errors.
//!
//! Every list is in a stable order and nothing depends on the machine, so the JSON is
//! byte-identical on every operating system for the same repository.

use std::collections::BTreeMap;
use std::fmt;

use codebase_model::contract::{Env, Network, ReadyWhen, Resources};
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

/// The text of an engine's message with a newline, a carriage return and a tab written `\n`,
/// `\r` and `\t`, as the author of the expression wrote them: the message of a regex error
/// has several lines, and [`escape`] would print each newline as `\u{a}` (NB-0101 N4). The
/// other control characters are left for [`escape`].
#[must_use]
pub(crate) fn as_written(text: &str) -> String {
    text.replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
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
    /// `junit:<glob>` entries, as written (MIS-0041); absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<String>,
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
    pub ready_when: Option<ReadyWhen>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interactive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<bool>,
    /// The variant a git hook runs on the staged files (MIS-0094). Not part of the plan's JSON:
    /// it is read by the hook that plans the task.
    #[serde(skip)]
    #[schemars(skip)]
    pub staged: Option<codebase_model::contract::StagedVariant>,
    /// The tables that define the task for this project: `[tasks.<name>]`, then
    /// `[project."x".tasks.<name>]`.
    pub defined: Vec<Origin>,
    /// For each field a contract states, where: the one that sets a scalar, every one that
    /// adds to a list or a table.
    pub provenance: BTreeMap<String, Vec<Origin>>,
    /// For a task instance (a step with a `matrix`, MIS-0051): the literal axes of the
    /// instance and their values, `CODEBASE_MATRIX_<AXIS>` in its environment; absent for every
    /// task that is no instance. The id of an instance is `<project>#<name>[<axis>=<value>,...]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub matrix: BTreeMap<String, String>,
    /// The steps of the workflows of the targets that select this task, sorted; absent when
    /// none does (a task of a target that is no workflow, or that only a `needs` brings).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflow_steps: Vec<WorkflowStep>,
    /// With `--affected` (MIS-0039): why the change reaches the task, one reason per kind,
    /// sorted by kind; absent for a task planned only because an affected task needs it, and
    /// without `--affected`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_by: Vec<Reason>,
    /// For a task an engine produced (MIS-0098): which engine, and the digests the key holds;
    /// absent for every task a `[tasks]` table wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineInfo>,
}

/// The engine behind a task: what the key of the task holds besides its command (`docs/cache.md`,
/// component `engine`) and what the run needs to read its output (`docs/run.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct EngineInfo {
    /// The capability the task is named after.
    pub capability: String,
    pub engine: String,
    /// `check`.
    pub mode: String,
    /// The entry of the toolchain the engine runs with.
    pub tool: String,
    /// The parser of the output, as the adapter names it; absent when the exit code is the
    /// verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse: Option<String>,
    /// The options of the parser, as the adapter writes them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parse_options: BTreeMap<String, String>,
    /// SHA-256 of the engine file as the merge of the layers left it, 64 lower-case hex digits.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub file_digest: String,
    /// SHA-256 of the canonical JSON of the settings of the capability for the project; of
    /// nothing at all when it has none.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub settings_digest: String,
    /// The config the engine's renderer made from the settings (MIS-0100); absent when the
    /// engine names no renderer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<EngineConfig>,
}

/// The config rendered for an engine task: where it is written, whose digest the key holds, and
/// what `codebase explain engine` says of it. The bytes are what the run writes; nothing is
/// written by the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct EngineConfig {
    /// The renderer: `rustfmt-toml`.
    pub renderer: String,
    /// From the root of the repository, with `/`: `.codebase/engines/<engine>/<digest>/<file>`.
    pub path: String,
    /// SHA-256 of the bytes of the file, 64 lower-case hex digits: the directory it is in.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub digest: String,
    /// The bytes of the file.
    #[serde(skip)]
    pub bytes: Vec<u8>,
    /// What the settings became.
    #[serde(skip)]
    pub translated: Vec<codebase_model::contract::Translated>,
    /// The keys of `native`.
    #[serde(skip)]
    pub native: Vec<codebase_model::contract::Entry>,
    /// The `native_file` and the keys it gave.
    #[serde(skip)]
    pub native_file: Option<(String, Vec<codebase_model::contract::Entry>)>,
}

/// What the binary reads of the capabilities and engines for the plan to turn into a task
/// (MIS-0098): the plan itself reads no layer.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSpec {
    pub project: String,
    pub capability: String,
    /// The task, or why it could not be made (CBK-0660, CBK-0662, CBK-0663). Neither is used
    /// when the contract has a task of the same name for the project.
    pub outcome: Result<EngineTask, Error>,
}

/// A task an engine makes.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineTask {
    /// The command line, `{project}` and `{files}` already filled.
    pub run: String,
    /// The `selects` of the engine, relative to the project.
    pub inputs: Vec<String>,
    /// The variables the task passes from the environment.
    pub pass: Vec<String>,
    /// The engine file: where the task is defined.
    pub origin: Origin,
    pub info: EngineInfo,
}

/// What makes a task affected by a change (`docs/plan.md`, "Affected tasks"). The order is
/// the order of the names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReasonKind {
    /// The resolved task differs from the one at the merge base, or did not exist there.
    Definition,
    /// A changed path belongs to a project the task's project depends on, directly or not.
    DependencyProject,
    /// Every task is affected: the plan at the merge base cannot be compared with this one.
    Everything,
    /// `codebase.lock`, a manifest of `tools/`, an environment file, `[env]` or `[toolchain]`.
    Global,
    /// A changed path matches an entry of `inputs`.
    Input,
    /// A lockfile of an ecosystem of the task's project changed.
    Lockfile,
    /// A manifest of the task's project changed.
    Manifest,
    /// A task it needs is affected.
    Needs,
    /// The task has no `inputs`: any changed path reaches it.
    NoInputs,
    /// An entry of `inputs` that the matcher cannot read: any changed path reaches it.
    UnsupportedInput,
}

impl ReasonKind {
    /// The name of the JSON form.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Definition => "definition",
            Self::DependencyProject => "dependency-project",
            Self::Everything => "everything",
            Self::Global => "global",
            Self::Input => "input",
            Self::Lockfile => "lockfile",
            Self::Manifest => "manifest",
            Self::Needs => "needs",
            Self::NoInputs => "no-inputs",
            Self::UnsupportedInput => "unsupported-input",
        }
    }
}

/// One reason a task is affected.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Reason {
    pub kind: ReasonKind,
    /// The first changed path behind the reason, in byte order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// How many changed paths are behind the reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub count: Option<u32>,
    /// For `needs`: the first affected task it needs, in the order of the plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// For `unsupported-input`, the entry as written; for `global` with no changed path,
    /// `[env]` or `[toolchain]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

impl Reason {
    /// The reason for a terminal: its kind, then what it points at.
    #[must_use]
    pub fn render(&self, everything: Option<&str>) -> String {
        let mut out = self.kind.as_str().to_owned();
        if let Some(path) = &self.path {
            out.push(' ');
            out.push_str(&escape(path));
            if let Some(more) = self.count.and_then(|c| c.checked_sub(1)).filter(|m| *m > 0) {
                out.push_str(&format!(" (+{more})"));
            }
        }
        if let Some(task) = &self.task {
            out.push(' ');
            out.push_str(&escape(task));
        }
        if let Some(entry) = &self.entry {
            out.push(' ');
            out.push_str(&escape(entry));
        }
        if let (ReasonKind::Everything, Some(why)) = (self.kind, everything) {
            out.push_str(": ");
            out.push_str(&escape(why));
        }
        out
    }
}

/// What `--affected` compared (MIS-0039).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Affected {
    /// The revision as given to `--base`.
    pub base: String,
    /// The full id of the merge base of the revision and `HEAD`.
    pub merge_base: String,
    /// The full id of `HEAD`.
    pub head: String,
    /// The changed paths, from the merge base to the working tree, sorted by bytes.
    pub changed: Vec<String>,
    /// Why every task is affected, when the plan at the merge base cannot be compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub everything: Option<String>,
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
    /// The step as written: a string step's text, a table step's `id`.
    pub step: String,
}

/// A step of a workflow as a node of the plan (DEC-0057): no process, only an order. A task of
/// the step starts after every step it needs has ended and succeeded; the step ends when its
/// tasks have. No edge joins the tasks of the steps: the order is these nodes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct PlanStep {
    /// The name of the workflow.
    pub workflow: String,
    /// A string step's text, a table step's `id`.
    pub id: String,
    /// The 1-based position of the step in the workflow's `steps`.
    #[schemars(range(min = 1))]
    pub position: u32,
    /// The targets of the step as written (none for a gate).
    pub targets: Vec<String>,
    /// The ids of the steps it needs, in the order written.
    pub needs: Vec<String>,
    /// `targets = []`: no task, its state comes from the steps it needs.
    pub gate: bool,
    /// The tasks its targets select, and the built-in steps (`codebase:check`), in the order of
    /// the plan: the built-ins first.
    pub tasks: Vec<String>,
    /// With `--affected`: no task of the step is affected, so it will be skipped (and counts as
    /// passed for the steps that need it). Absent otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_affected: bool,
    /// For an instance of a step with a `matrix` (DEC-0058): the value of each axis, `project`
    /// and `platform` included. Absent otherwise.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub matrix: BTreeMap<String, String>,
    /// The `when` of the step, as written; absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// The result of the `when` for this instance; absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_value: Option<bool>,
    /// What the `when` read: the names of `env` (never a value) and the values of `ci`,
    /// `git`, `platform` and `affected` it used; absent without a `when`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_inputs: Option<WhenInputs>,
    /// Why the instance is skipped before any task starts: its `when` is false, or its
    /// platform is not the run's (it counts as passed, DEC-0057 6); absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<SkipReason>,
    /// Where the step is written: the entry of the text it comes from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// Why an instance of a step is skipped at plan time (DEC-0058).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SkipReason {
    /// Its `when` is false.
    When,
    /// Its `platform` is not the run's.
    Platform,
}

impl SkipReason {
    /// The name of the JSON form.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::When => "when",
            Self::Platform => "platform",
        }
    }
}

/// What a `when` read, for the plan to explain a skip. Never a value of `env`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct WhenInputs {
    /// The names of `env` it reads, sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
    /// The value of `ci`, when it reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci: Option<bool>,
    /// The value of `affected`, when it reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected: Option<bool>,
    /// The fields of `git` it reads, with their values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub git: BTreeMap<String, String>,
    /// The fields of `platform` it reads, with their values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform: BTreeMap<String, String>,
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
    /// The steps of the workflows of the targets that have a table step or a `needs`, each
    /// after the steps it needs, a workflow after the one before it among the targets; absent
    /// when no target is such a workflow (MIS-0050).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<PlanStep>,
    /// With `--affected` (MIS-0039): what was compared; absent without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected: Option<Affected>,
}

impl Plan {
    /// The JSON form: two-space indentation, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// One line per built-in step, then one per task, in order, with what it needs. With
    /// `--affected`, a first line says what was compared, and each affected task ends with its
    /// first reason.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if let Some(affected) = &self.affected {
            out.push_str(&format!(
                "affected since {} ({}): {} changed paths\n",
                escape(&affected.merge_base),
                escape(&affected.base),
                affected.changed.len()
            ));
        }
        let everything = self.affected.as_ref().and_then(|a| a.everything.as_deref());
        for step in &self.steps {
            out.push_str(if step.gate { "gate " } else { "step " });
            out.push_str(&format!("{}/{}", escape(&step.workflow), escape(&step.id)));
            if !step.needs.is_empty() {
                let needs: Vec<String> = step.needs.iter().map(|n| escape(n)).collect();
                out.push_str("  needs ");
                out.push_str(&needs.join(", "));
            }
            let count = step.tasks.len();
            out.push_str(&format!(
                "  {count} {}",
                if count == 1 { "task" } else { "tasks" }
            ));
            if step.not_affected {
                out.push_str("  not affected");
            }
            if let (Some(when), Some(value)) = (&step.when, step.when_value) {
                out.push_str(&format!("  when `{}` is {value}", escape(when)));
            }
            if let Some(reason) = step.reason {
                out.push_str(&format!("  skipped: {}", reason.as_str()));
            }
            out.push('\n');
        }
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
            if let Some(reason) = task.affected_by.first() {
                out.push_str("  affected by ");
                out.push_str(&reason.render(everything));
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
/// `origin`. With steps, `task` and `needs` may name a step (`step <workflow>/<id>`).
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
    /// An error by the standard of DEC-0039, with no cycle.
    #[must_use]
    pub fn new(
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

    /// True when the error is a problem of the contract and not of the plan: a `when` that
    /// cannot be evaluated (`CBK-0362` to `CBK-0364`), or a `matrix` or `when` the contract
    /// refuses (`CBK-0573` to `CBK-0579`, found when the plan is made from a contract not
    /// checked before). `codebase` exits 2 for it, 1 for the rest.
    #[must_use]
    pub fn is_contract(&self) -> bool {
        codebase_rules::codes::WHEN.contains(&self.code)
            || codebase_model::contract::codes::MATRIX.contains(&self.code)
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
