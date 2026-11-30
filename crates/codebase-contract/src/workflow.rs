//! The rules of `[workflows.<name>]` (MIS-0033, the form of `design/02`): a workflow is a
//! named list of steps, each a target of `codebase plan` or a built-in step `codebase:<name>`.
//! These are the problems a contract shows without the workspace: a step that selects nothing
//! is found by the plan, which knows the projects.

use std::collections::BTreeSet;

use crate::schema::Contract;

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

/// A problem of a workflow: the workflow, the index of the step when it is one step's, and
/// what, why and fix of DEC-0039 (the code is CBK-0539).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowProblem {
    pub workflow: String,
    /// 0-based; `None` for the workflow itself.
    pub step: Option<usize>,
    pub what: String,
    pub why: &'static str,
    pub fix: String,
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
/// a task (no shadowing), a workflow with no steps, a step that names a workflow (no nesting),
/// a `codebase:` step that is no built-in.
#[must_use]
pub fn workflow_problems(contract: &Contract) -> Vec<WorkflowProblem> {
    let tasks = task_names(contract);
    let mut out = Vec::new();
    for (name, workflow) in &contract.workflows {
        if tasks.contains(name.as_str()) {
            out.push(WorkflowProblem {
                workflow: name.clone(),
                step: None,
                what: format!("workflow `{name}` has the name of a task"),
                why: "a target names a task or a workflow; a workflow named like a task would hide it",
                fix: format!("rename the workflow `{name}` or the task"),
            });
        }
        if workflow.steps.is_empty() {
            out.push(WorkflowProblem {
                workflow: name.clone(),
                step: None,
                what: format!("workflow `{name}` has no steps"),
                why: "a workflow runs the targets of its steps, and one with none would run nothing",
                fix: format!("list the targets of `{name}` in `steps`, or remove the workflow"),
            });
        }
        for (index, text) in workflow.steps.iter().enumerate() {
            let at = format!("workflow `{name}`, step {} (`{text}`)", index + 1);
            match Step::of(text) {
                Step::Builtin(builtin) if !BUILTINS.contains(&builtin) => {
                    out.push(WorkflowProblem {
                        workflow: name.clone(),
                        step: Some(index),
                        what: format!(
                            "{at} is no built-in step; the built-ins are {}",
                            builtins_shown()
                        ),
                        why: "a step that starts with `codebase:` runs a command of Codebase itself, and only the built-ins are known",
                        fix: format!("write one of {}, or remove the step", builtins_shown()),
                    });
                }
                Step::Target(target) if contract.workflows.contains_key(target) => {
                    out.push(WorkflowProblem {
                        workflow: name.clone(),
                        step: Some(index),
                        what: format!("{at} names a workflow"),
                        why: "a step is a target of tasks or a built-in step: a workflow does not run another",
                        fix: format!("write the steps of `{target}` in `{name}` instead"),
                    });
                }
                Step::Builtin(_) | Step::Target(_) => {}
            }
        }
    }
    out
}
