//! The rules of `[workflows.<name>]` (MIS-0033, the form of `design/02`): a workflow is a
//! named list of steps, each a target of `codebase plan` or a built-in step `codebase:<name>`.
//! These are the problems a contract shows without the workspace: a step that selects nothing
//! is found by the plan, which knows the projects. A step is a string or a table with an `id`,
//! `targets` and `needs` (MIS-0050, DEC-0057).

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostic::codes;
use crate::schema::{Contract, StepEntry};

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
                what: format!("workflow `{name}` has no steps"),
                why: "a workflow runs the targets of its steps, and one with none would run nothing",
                fix: format!("list the targets of `{name}` in `steps`, or remove the workflow"),
            });
        }
        for (index, entry) in workflow.steps.iter().enumerate() {
            targets(contract, name, index, entry, &mut out);
        }
        steps(name, &workflow.steps, &mut out);
    }
    out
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
                out.push(WorkflowProblem {
                    code: codes::WORKFLOW,
                    workflow: name.to_owned(),
                    step: Some(index),
                    what: format!(
                        "{shown} is no built-in step; the built-ins are {}",
                        builtins_shown()
                    ),
                    why: "a step that starts with `codebase:` runs a command of Codebase itself, and only the built-ins are known",
                    fix: format!("write one of {}, or remove the step", builtins_shown()),
                });
            }
            Step::Target(target) if contract.workflows.contains_key(target) => {
                out.push(WorkflowProblem {
                    code: codes::WORKFLOW,
                    workflow: name.to_owned(),
                    step: Some(index),
                    what: format!("{shown} names a workflow"),
                    why: "a step is a target of tasks or a built-in step: a workflow does not run another",
                    fix: format!("write the steps of `{target}` in `{name}` instead"),
                });
            }
            Step::Builtin(_) | Step::Target(_) => {}
        }
    }
}

/// The problems of the steps of a workflow as a graph: ids, `needs`, gates, cycles.
fn steps(name: &str, entries: &[StepEntry], out: &mut Vec<WorkflowProblem>) {
    let problem =
        |code: &'static str, index: usize, what: String, why: &'static str, fix: String| {
            WorkflowProblem {
                code,
                workflow: name.to_owned(),
                step: Some(index),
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
