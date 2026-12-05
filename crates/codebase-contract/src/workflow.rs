//! The rules of `[workflows.<name>]` (MIS-0033, the form of `design/02`): a workflow is a
//! named list of steps, each a target of `codebase plan` or a built-in step `codebase:<name>`.
//! These are the problems a contract shows without the workspace: a step that selects nothing
//! is found by the plan, which knows the projects. A step is a string or a table with an `id`,
//! `targets` and `needs` (MIS-0050, DEC-0057).

use std::collections::{BTreeMap, BTreeSet};

use codebase_tools::Platform;

use crate::diagnostic::codes;
use crate::schema::{Contract, FIXES, HookEvent, HookStep, SCOPES, StepEntry, StepTable};

/// The prefix of a built-in step.
pub const BUILTIN_PREFIX: &str = "codebase:";

/// The built-in steps, without their prefix: `codebase:check` runs the repository's own
/// `codebase check`.
pub const BUILTINS: [&str; 1] = ["check"];

/// What a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step<'s> {
    /// A built-in step, `codebase:<name>`, by its name; the name may be no built-in.
    Builtin(&'s str),
    /// A target of `codebase plan`, as written.
    Target(&'s str),
}

impl<'s> Step<'s> {
    /// Reads a step as written.
    #[must_use]
    pub fn of(text: &'s str) -> Self {
        text.strip_prefix(BUILTIN_PREFIX)
            .map_or(Self::Target(text), Self::Builtin)
    }
}

/// The built-in steps as they are written, for a message: `` `codebase:check` ``.
#[must_use]
pub fn builtins_shown() -> String {
    let shown: Vec<String> = BUILTINS
        .iter()
        .map(|name| format!("`{BUILTIN_PREFIX}{name}`"))
        .collect();
    shown.join(", ")
}

/// A problem of a workflow: the code, the workflow, the index of the step when it is one
/// step's, and what, why and fix of DEC-0039.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowProblem {
    pub code: &'static str,
    pub workflow: String,
    /// 0-based; `None` for the workflow itself.
    pub step: Option<usize>,
    /// The key of the step's table the problem is about (`matrix`, `when`), for its line.
    pub key: Option<&'static str>,
    pub what: String,
    pub why: &'static str,
    pub fix: String,
}

/// Whether `id` is a valid id of a step: 1 to 64 characters, ASCII letters, digits, `-`, `_`
/// and `.`, starting with a letter or a digit.
#[must_use]
pub fn valid_step_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The names of the tasks of a contract: `[tasks.<name>]` and `[project."x".tasks.<name>]`.
fn task_names(contract: &Contract) -> BTreeSet<&str> {
    contract
        .tasks
        .keys()
        .chain(contract.project.values().flat_map(|p| p.tasks.keys()))
        .map(String::as_str)
        .collect()
}

/// Every problem of the workflows of `contract`, by workflow then step: a workflow named like
/// a task (no shadowing), a workflow with no steps, a target of a step that names a workflow
/// (no nesting), a `codebase:` target that is no built-in, and the problems of the steps as
/// tables: an id that is not valid or is listed twice, `needs` that name no step, a step that
/// needs itself, a cycle among the `needs`, a gate that needs nothing, an empty target.
#[must_use]
pub fn workflow_problems(contract: &Contract) -> Vec<WorkflowProblem> {
    let tasks = task_names(contract);
    let mut out = Vec::new();
    for (name, workflow) in &contract.workflows {
        if tasks.contains(name.as_str()) {
            out.push(WorkflowProblem {
                code: codes::WORKFLOW,
                workflow: name.clone(),
                step: None,
                key: None,
                what: format!("workflow `{name}` has the name of a task"),
                why: "a target names a task or a workflow; a workflow named like a task would hide it",
                fix: format!("rename the workflow `{name}` or the task"),
            });
        }
        if workflow.steps.is_empty() {
            out.push(WorkflowProblem {
                code: codes::WORKFLOW,
                workflow: name.clone(),
                step: None,
                key: None,
                what: format!("workflow `{name}` has no steps"),
                why: "a workflow runs the targets of its steps, and one with none would run nothing",
                fix: format!("list the targets of `{name}` in `steps`, or remove the workflow"),
            });
        }
        for (index, entry) in workflow.steps.iter().enumerate() {
            targets(contract, name, index, entry, &mut out);
        }
        steps(name, &workflow.steps, &mut out);
        for (index, entry) in workflow.steps.iter().enumerate() {
            if let StepEntry::Table(table) = entry {
                matrix(name, index, table, &mut out);
            }
        }
    }
    out
}

/// The most axes a `matrix` may have.
pub const MAX_AXES: usize = 4;
/// The most values an axis may have.
pub const MAX_VALUES: usize = 64;
/// The most instances one step may expand to (the product of its axes).
pub const MAX_INSTANCES: usize = 256;

/// Whether `name` is a valid axis name: 1 to 32 characters, lowercase ASCII letters, digits
/// and `_`, starting with a letter.
#[must_use]
pub fn valid_axis_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether `value` is a valid value of a literal axis: 1 to 64 ASCII letters, digits, `.`,
/// `_`, `-` and `/`.
#[must_use]
pub fn valid_axis_value(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// The values of an axis as text, when the axis is a list of strings.
#[must_use]
pub fn axis_values(value: &serde_json::Value) -> Option<Vec<&str>> {
    value
        .as_array()?
        .iter()
        .map(serde_json::Value::as_str)
        .collect()
}

/// The problems of the `matrix` of one step that need no workspace (DEC-0058 1 to 6): the
/// count and names of the axes, the values of each, the platform ids, a matrix on a gate.
/// Every one depends on the step's own table, which a later text replaces whole, so each is
/// found per text.
fn matrix(name: &str, index: usize, table: &StepTable, out: &mut Vec<WorkflowProblem>) {
    let Some(axes) = &table.matrix else {
        return;
    };
    let at = format!("workflow `{name}`, step {} (`{}`)", index + 1, table.id);
    let mut problem = |code: &'static str, what: String, why: &'static str, fix: String| {
        out.push(WorkflowProblem {
            code,
            workflow: name.to_owned(),
            step: Some(index),
            key: Some("matrix"),
            what,
            why,
            fix,
        });
    };
    if table
        .targets
        .iter()
        .flatten()
        .any(|target| matches!(Step::of(target), Step::Builtin(name) if BUILTINS.contains(&name)))
    {
        problem(
            codes::MATRIX_BUILTIN,
            format!(
                "{at} has a `matrix` and the built-in step {}",
                builtins_shown()
            ),
            "a built-in step is planned once for the whole run, so a matrix over it would expand nothing",
            "move the built-in step to a step of its own without a `matrix`".to_owned(),
        );
    }
    if table.targets.as_ref().is_some_and(Vec::is_empty) {
        problem(
            codes::MATRIX_GATE,
            format!("{at} is a gate (`targets = []`) with a `matrix`"),
            "a gate has no task to expand: its state comes from the steps it needs",
            "remove the `matrix` of the gate, or give the step targets".to_owned(),
        );
    }
    if axes.is_empty() {
        problem(
            codes::MATRIX_AXIS,
            format!("{at} has a `matrix` with no axis"),
            "a matrix expands a step over its axes, and with none there is nothing to expand",
            "add an axis (`project`, `platform` or a name of your own), or remove the `matrix`"
                .to_owned(),
        );
    }
    if axes.len() > MAX_AXES {
        problem(
            codes::MATRIX_AXIS,
            format!(
                "{at} has a `matrix` of {} axes, and the most is {MAX_AXES}",
                axes.len()
            ),
            "the instances of a matrix are the product of its axes, and more than four make a plan nobody can read",
            format!("keep at most {MAX_AXES} axes"),
        );
    }
    for (axis, value) in axes {
        if !valid_axis_name(axis) {
            problem(
                codes::MATRIX_AXIS,
                format!("{at} has a `matrix` axis named `{axis}`, which is not a valid name"),
                "an axis name is 1 to 32 lowercase ASCII letters, digits and `_`, starting with a letter: it becomes `CODEBASE_MATRIX_<AXIS>` in the environment of a task",
                "write a name such as `target` or `node_version`".to_owned(),
            );
            continue;
        }
        if axis == "project" {
            if value.as_str().is_none_or(|text| text.trim().is_empty()) {
                problem(
                    codes::MATRIX_PROJECT,
                    format!("{at}: the `project` axis of the `matrix` is not a selector"),
                    "`project` is one selector string, read as the selectors of `for`: `kind:crate`, `tag:ui`, `path:apps/*`",
                    "write a string such as `project = \"kind:crate\"`".to_owned(),
                );
            }
            continue;
        }
        let Some(values) = axis_values(value) else {
            problem(
                codes::MATRIX_VALUES,
                format!("{at}: the axis `{axis}` of the `matrix` is not a list of strings"),
                "an axis lists the values it takes, each a string",
                format!("write `{axis} = [\"a\", \"b\"]`"),
            );
            continue;
        };
        if values.is_empty() {
            problem(
                codes::MATRIX_VALUES,
                format!("{at}: the axis `{axis}` of the `matrix` has no value"),
                "an axis with no value would expand the step to no instance",
                format!("list at least one value for `{axis}`, or remove the axis"),
            );
        }
        if values.len() > MAX_VALUES {
            problem(
                codes::MATRIX_VALUES,
                format!(
                    "{at}: the axis `{axis}` of the `matrix` has {} values, and the most is {MAX_VALUES}",
                    values.len()
                ),
                "an axis is a short list: every value multiplies the instances of the step",
                format!("keep at most {MAX_VALUES} values in `{axis}`"),
            );
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for text in &values {
            if !seen.insert(text) {
                problem(
                    codes::MATRIX_VALUES,
                    format!("{at}: the axis `{axis}` of the `matrix` lists `{text}` twice"),
                    "a value listed twice would be two instances with one id",
                    format!("remove one `{text}` from `{axis}`"),
                );
            }
        }
        for text in &values {
            if axis == "platform" {
                if Platform::from_id(text).is_none() {
                    let ids: Vec<&str> = Platform::ALL.iter().map(|p| p.id()).collect();
                    problem(
                        codes::MATRIX_PLATFORM,
                        format!(
                            "{at}: `{text}` in the `platform` axis of the `matrix` is no platform id"
                        ),
                        "the instance whose id is the platform of the run is the one that runs",
                        format!("write one of {}", ids.join(", ")),
                    );
                }
            } else if !valid_axis_value(text) {
                problem(
                    codes::MATRIX_VALUES,
                    format!(
                        "{at}: `{text}` in the axis `{axis}` of the `matrix` is not a valid value"
                    ),
                    "a value is 1 to 64 ASCII letters, digits, `.`, `_`, `-` and `/`: it is set in the environment of the tasks and written in the ids of the instances",
                    "write a value such as `18`, `x86_64-unknown-linux-gnu` or `stable`".to_owned(),
                );
            }
        }
    }
}

/// The problems of the targets of one step.
fn targets(
    contract: &Contract,
    name: &str,
    index: usize,
    entry: &StepEntry,
    out: &mut Vec<WorkflowProblem>,
) {
    let at = format!("workflow `{name}`, step {} (`{}`)", index + 1, entry.id());
    for text in entry.targets() {
        if text.is_empty() {
            out.push(WorkflowProblem {
                code: codes::STEP_EMPTY_TARGET,
                workflow: name.to_owned(),
                step: Some(index),
                key: None,
                what: format!("{at} has an empty entry in `targets`"),
                why: "a target is `name`, `project#name`, `selector#name` or a built-in step, and an empty string selects nothing",
                fix: "write a target, or remove the entry; `targets = []` makes the step a gate"
                    .to_owned(),
            });
            continue;
        }
        let shown = if entry.is_text() {
            at.clone()
        } else {
            format!("{at}, target `{text}`")
        };
        match Step::of(text) {
            Step::Builtin(builtin) if !BUILTINS.contains(&builtin) => {
                out.push(unknown_builtin(name, index, &shown));
            }
            Step::Target(target) if contract.workflows.contains_key(target) => {
                out.push(WorkflowProblem {
                    code: codes::WORKFLOW,
                    workflow: name.to_owned(),
                    step: Some(index),
                    key: None,
                    what: format!("{shown} names a workflow"),
                    why: "a step is a target of tasks or a built-in step: a workflow does not run another",
                    fix: format!("write the steps of `{target}` in `{name}` instead"),
                });
            }
            Step::Builtin(_) | Step::Target(_) => {}
        }
    }
}

/// A `codebase:` target that is no built-in, `shown` as the message names it.
fn unknown_builtin(name: &str, index: usize, shown: &str) -> WorkflowProblem {
    WorkflowProblem {
        code: codes::WORKFLOW,
        workflow: name.to_owned(),
        step: Some(index),
        key: None,
        what: format!(
            "{shown} is no built-in step; the built-ins are {}",
            builtins_shown()
        ),
        why: "a step that starts with `codebase:` runs a command of Codebase itself, and only the built-ins are known",
        fix: format!("write one of {}, or remove the step", builtins_shown()),
    }
}

/// The problems of `contract` that [`workflow_problems`] gives for a `codebase:` target that is
/// no built-in (CBK-0539): they depend on the text alone, so a text with `extends` reports them
/// too (MIS-0060, NB-0099), while the other problems of CBK-0539 need the merged contract.
#[must_use]
pub(crate) fn unknown_builtins(contract: &Contract) -> Vec<WorkflowProblem> {
    let mut out = Vec::new();
    for (name, workflow) in &contract.workflows {
        for (index, entry) in workflow.steps.iter().enumerate() {
            let at = format!("workflow `{name}`, step {} (`{}`)", index + 1, entry.id());
            for text in entry.targets() {
                if let Step::Builtin(builtin) = Step::of(text)
                    && !BUILTINS.contains(&builtin)
                {
                    let shown = if entry.is_text() {
                        at.clone()
                    } else {
                        format!("{at}, target `{text}`")
                    };
                    out.push(unknown_builtin(name, index, &shown));
                }
            }
        }
    }
    out
}

/// The problems of the steps of a workflow as a graph: ids, `needs`, gates, cycles.
fn steps(name: &str, entries: &[StepEntry], out: &mut Vec<WorkflowProblem>) {
    let problem =
        |code: &'static str, index: usize, what: String, why: &'static str, fix: String| {
            WorkflowProblem {
                code,
                workflow: name.to_owned(),
                step: Some(index),
                key: None,
                what,
                why,
                fix,
            }
        };
    let at = |index: usize, entry: &StepEntry| {
        format!("workflow `{name}`, step {} (`{}`)", index + 1, entry.id())
    };
    // The first entry of each id: a string listed twice is one step, a table is not.
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let table = !entry.is_text();
        if table && !valid_step_id(entry.id()) {
            out.push(problem(
                codes::STEP_ID,
                index,
                format!("{} has an id that is not valid", at(index, entry)),
                "an id is 1 to 64 characters: ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit, so that `needs` and the reports can name the step",
                "write an id such as `fmt` or `unit-tests`".to_owned(),
            ));
        }
        match first.get(entry.id()) {
            None => {
                first.insert(entry.id(), index);
            }
            Some(&earlier) => {
                let other = entries.get(earlier);
                if table || other.is_some_and(|e| !e.is_text()) {
                    out.push(problem(
                        codes::STEP_DUPLICATE,
                        index,
                        format!(
                            "{} has the id of step {}, which comes first",
                            at(index, entry),
                            earlier + 1
                        ),
                        "ids are unique in a workflow, a string step's id is its text, and a table is not merged with another step: two steps with one id would be one step with two meanings",
                        "give one of them another id, or remove it".to_owned(),
                    ));
                }
            }
        }
    }
    let mut graph: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if first.get(entry.id()) != Some(&index) {
            continue;
        }
        let mut needed: Vec<&str> = Vec::new();
        for need in entry.needs() {
            if need == entry.id() {
                out.push(problem(
                    codes::STEP_SELF_NEED,
                    index,
                    format!("{} needs itself", at(index, entry)),
                    "a step starts after the steps it needs, so a step that needs itself could never start",
                    format!("remove `{need}` from the `needs` of `{need}`"),
                ));
            } else if !first.contains_key(need.as_str()) {
                let ids: Vec<String> = first.keys().map(|id| format!("`{id}`")).collect();
                out.push(problem(
                    codes::STEP_UNKNOWN_NEED,
                    index,
                    format!(
                        "{} needs `{need}`, which is no step of workflow `{name}`",
                        at(index, entry)
                    ),
                    "`needs` names the id of a step of the same workflow",
                    format!(
                        "write one of the ids of the workflow ({}), or add the step",
                        ids.join(", ")
                    ),
                ));
            } else if !needed.contains(&need.as_str()) {
                needed.push(need);
            }
        }
        graph.insert(entry.id(), needed);
        if entry.is_gate() && entry.needs().is_empty() {
            out.push(problem(
                codes::STEP_GATE,
                index,
                format!(
                    "{} is a gate (`targets = []`) that needs nothing",
                    at(index, entry)
                ),
                "a gate has no task: its state comes from the steps it needs, and with none it would pass whatever happens",
                "add `needs = [...]` with the steps the gate waits for, or give the step targets"
                    .to_owned(),
            ));
        }
    }
    cycles(name, entries, &first, &graph, out);
}

/// One problem for every step on a cycle among the `needs`, smallest first: the cycle written
/// from its first step, so that each line says which entry makes the step need the next.
fn cycles(
    name: &str,
    entries: &[StepEntry],
    first: &BTreeMap<&str, usize>,
    graph: &BTreeMap<&str, Vec<&str>>,
    out: &mut Vec<WorkflowProblem>,
) {
    // Kahn: what is left once every step whose needs are done is removed is on a cycle, or
    // needs one.
    let mut waiting: BTreeMap<&str, usize> =
        graph.iter().map(|(id, needs)| (*id, needs.len())).collect();
    let mut dependants: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, needs) in graph {
        for need in needs {
            dependants.entry(need).or_default().push(id);
        }
    }
    let mut ready: Vec<&str> = waiting
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| *id)
        .collect();
    while let Some(id) = ready.pop() {
        waiting.remove(id);
        for dependant in dependants.get(id).into_iter().flatten() {
            if let Some(count) = waiting.get_mut(dependant) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    ready.push(dependant);
                }
            }
        }
    }
    let left: BTreeSet<&str> = waiting.keys().copied().collect();
    let reaches = |from: &str| -> BTreeSet<&str> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            for to in graph.get(id).into_iter().flatten() {
                if left.contains(to) && seen.insert(to) {
                    stack.push(to);
                }
            }
        }
        seen
    };
    let mut reported: BTreeSet<&str> = BTreeSet::new();
    for &start in &left {
        if reported.contains(start) {
            continue;
        }
        let path = shortest_cycle(graph, start, &left);
        if path.is_empty() {
            continue;
        }
        let ahead = reaches(start);
        for node in &left {
            if *node == start || (ahead.contains(node) && reaches(node).contains(start)) {
                reported.insert(node);
            }
        }
        let shown = path.join(" -> ");
        for (position, id) in path.iter().enumerate().take(path.len().saturating_sub(1)) {
            let Some(index) = first.get(id).copied() else {
                continue;
            };
            let next = path.get(position + 1).copied().unwrap_or(start);
            out.push(WorkflowProblem {
                code: codes::STEP_CYCLE,
                workflow: name.to_owned(),
                step: Some(index),
                key: None,
                what: format!(
                    "workflow `{name}`, step {} (`{id}`) needs `{next}`, in a cycle of steps: {shown}",
                    index + 1
                ),
                why: "a step starts after the steps it needs, so steps that need each other in a cycle could never start",
                fix: format!(
                    "remove `{next}` from the `needs` of `{id}`, or another entry of the cycle"
                ),
            });
        }
    }
    // Entries are read for their position only.
    let _ = entries;
}

/// The shortest path from `start` back to itself within `within`, both ends included; empty
/// when there is none.
fn shortest_cycle<'g>(
    graph: &BTreeMap<&'g str, Vec<&'g str>>,
    start: &'g str,
    within: &BTreeSet<&'g str>,
) -> Vec<&'g str> {
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    let mut queue: std::collections::VecDeque<&str> = std::collections::VecDeque::new();
    queue.push_back(start);
    while let Some(node) = queue.pop_front() {
        for &to in graph.get(node).into_iter().flatten() {
            if to == start {
                let mut path = vec![node];
                let mut at = node;
                while at != start {
                    match parent.get(at) {
                        Some(previous) => {
                            at = previous;
                            path.push(at);
                        }
                        None => break,
                    }
                }
                path.reverse();
                path.push(start);
                return path;
            }
            if within.contains(to) && !parent.contains_key(to) {
                parent.insert(to, node);
                queue.push_back(to);
            }
        }
    }
    Vec::new()
}

/// A problem of a step of a git hook (MIS-0094): the same shape as [`WorkflowProblem`], placed
/// in `[hooks.<event>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookProblem {
    pub code: &'static str,
    pub event: HookEvent,
    /// 0-based index among the entries of the event; `None` for the event itself.
    pub step: Option<usize>,
    /// The key of the step's table the problem is about, for its line.
    pub key: Option<&'static str>,
    pub what: String,
    pub why: String,
    pub fix: String,
}

/// The problems of the steps of `[hooks.pre-commit]` and `[hooks.commit-msg]`. `whole` is
/// true when `contract` is the merged contract, or a text with no `extends`: a step that names
/// no task and no workflow is then a problem (CBK-0539); for a text with `extends` it is found
/// where the contract is merged, since a layer may define it.
#[must_use]
pub fn hook_problems(contract: &Contract, whole: bool) -> Vec<HookProblem> {
    let Some(hooks) = &contract.hooks else {
        return Vec::new();
    };
    let tasks = task_names(contract);
    let mut out = Vec::new();
    for event in HookEvent::ALL {
        let entries = hooks.spec(event).steps();
        let label = format!("hook `{}`", event.name());
        let wf = format!("hooks.{}", event.name());
        let mut matrix_found = Vec::new();
        let mut problem = |code: &'static str,
                           step: usize,
                           key: Option<&'static str>,
                           what: String,
                           why: &str,
                           fix: String| {
            out.push(HookProblem {
                code,
                event,
                step: Some(step),
                key,
                what,
                why: why.to_owned(),
                fix,
            });
        };
        for (index, entry) in entries.iter().enumerate() {
            let at = format!("{label}, step {} (`{}`)", index + 1, entry.id());
            if let StepEntry::Text(text) = entry
                && (text.is_empty() || text.starts_with(BUILTIN_PREFIX))
            {
                let step = HookStep::of(text);
                let (what, why, fix) = match step {
                    Some(step) if step.fits(event) => continue,
                    Some(_) => (
                        format!("`{text}` is not a step the `{}` hook can run", event.name()),
                        format!("`{text}` checks the message of the commit, which only the `commit-msg` hook has"),
                        format!("move `{text}` to `commit-msg`, or use `codebase:check` in `{}`", event.name()),
                    ),
                    None => (
                        format!("`{text}` is not a step the `{}` hook can run", event.name()),
                        "a step that starts with `codebase:` is a built-in step, and an empty one is none".to_owned(),
                        format!(
                            "write `codebase:check` (is `codebase check --staged`){} or the name of a task or workflow of the contract in `{}`",
                            if event == HookEvent::CommitMsg { ", `codebase:commit-msg` (is `codebase commit-msg FILE`)" } else { "" },
                            event.name()
                        ),
                    ),
                };
                problem(codes::HOOK_STEP, index, None, what, &why, fix);
                continue;
            }
            if let StepEntry::Table(table) = entry {
                if let Some(scope) = &table.scope
                    && !SCOPES.contains(&scope.as_str())
                {
                    problem(
                        codes::HOOK_SCOPE,
                        index,
                        Some("scope"),
                        format!("{at} has `scope = \"{scope}\"`, which is not a scope"),
                        "`scope` says where the step runs: on the staged files, or on the whole project",
                        format!("write one of {}", shown(&SCOPES)),
                    );
                }
                if let Some(fix) = &table.fix {
                    if FIXES.contains(&fix.as_str()) {
                        if table.scope.as_deref() != Some("staged") {
                            problem(
                                codes::HOOK_SCOPE,
                                index,
                                Some("fix"),
                                format!("{at} has `fix = \"restage\"` and no `scope = \"staged\"`"),
                                "a fix is written on the snapshot of the staged files, so it is only known for a step that runs on them",
                                "add `scope = \"staged\"` to the step, or remove `fix`".to_owned(),
                            );
                        }
                    } else {
                        problem(
                            codes::HOOK_SCOPE,
                            index,
                            Some("fix"),
                            format!("{at} has `fix = \"{fix}\"`, which is not a fix"),
                            "`fix` says what is done with the files a step changed",
                            format!("write one of {}", shown(&FIXES)),
                        );
                    }
                }
                matrix(&wf, index, table, &mut matrix_found);
                if !valid_step_id(&table.id) {
                    problem(
                        codes::STEP_ID,
                        index,
                        None,
                        format!("{at} has an id that is not valid"),
                        "an id is 1 to 64 characters: ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit, so that `needs` and the reports can name the step",
                        "write an id such as `fmt` or `unit-tests`".to_owned(),
                    );
                }
            }
            if whole {
                for target in entry.targets() {
                    let Step::Target(target) = Step::of(target) else {
                        continue;
                    };
                    let named = target.split_once('#').map_or(target, |(_, name)| name);
                    if target.is_empty()
                        || named.is_empty()
                        || tasks.contains(named)
                        || contract.workflows.contains_key(named)
                        || target.contains(['*', ':', ','])
                    {
                        continue;
                    }
                    problem(
                        codes::WORKFLOW,
                        index,
                        None,
                        format!(
                            "{at} names `{target}`, which is no task and no workflow of the contract"
                        ),
                        "a step of a hook is a reference to a task or a workflow, never a new command",
                        format!(
                            "define `[tasks.{named}]` or `[workflows.{named}]`, or write the name of one that exists"
                        ),
                    );
                }
            }
        }
        // Ids, duplicates, needs and cycles: the rules of a workflow, over the table steps and
        // the strings; a built-in step is no step of the graph a `needs` can name.
        let mut graph_problems = Vec::new();
        let graph: Vec<StepEntry> = entries
            .iter()
            .filter(|entry| !matches!(entry, StepEntry::Text(text) if HookStep::of(text).is_some()))
            .cloned()
            .collect();
        let positions: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| !matches!(entry, StepEntry::Text(text) if HookStep::of(text).is_some()))
            .map(|(index, _)| index)
            .collect();
        steps(&wf, &graph, &mut graph_problems);
        for found in matrix_found {
            out.push(HookProblem {
                code: found.code,
                event,
                step: found.step,
                key: found.key,
                what: found.what,
                why: found.why.to_owned(),
                fix: found.fix,
            });
        }
        for found in graph_problems {
            if found.code == codes::STEP_ID {
                continue;
            }
            out.push(HookProblem {
                code: found.code,
                event,
                step: found.step.and_then(|at| positions.get(at).copied()),
                key: None,
                what: found.what,
                why: found.why.to_owned(),
                fix: found.fix,
            });
        }
    }
    out
}

fn shown(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
