//! The services of a run (DEC-0080, MIS-0122): which persistent tasks a target selects directly
//! (they are `held`: they run until Ctrl-C), and the plan error of a task that could never get a
//! slot beside the services it needs.

use codebase_model::{Project, Workspace};
use codebase_plan::{Plan, Task};
use codebase_rules::Selector;

/// Whether `target` selects `task` directly: `name`, `project#name` or `selector#name`, as the
/// plan reads a target. A workflow's step that targets the task counts too (`workflow_steps`).
fn selects(target: &str, task: &Task, projects: &[Project]) -> bool {
    match target.split_once('#') {
        None => target == task.name,
        Some((left, name)) => {
            if name != task.name {
                return false;
            }
            let by_name = projects
                .iter()
                .find(|p| p.id == left || p.aliases.iter().any(|a| a == left));
            if let Some(project) = by_name {
                return project.id == task.project;
            }
            match Selector::parse(left) {
                Ok(selector) => projects
                    .iter()
                    .any(|p| p.id == task.project && selector.matches(p)),
                Err(_) => false,
            }
        }
    }
}

/// For each task of the plan, in order: whether it is a service that a target of the run selects
/// directly. A service reached only through `needs` is not held.
pub(super) fn held(plan: &Plan, workspace: &Workspace, targets: &[&str]) -> Vec<bool> {
    plan.tasks
        .iter()
        .map(|task| {
            task.persistent == Some(true)
                && (!task.workflow_steps.is_empty()
                    || targets
                        .iter()
                        .any(|target| selects(target, task, &workspace.projects)))
        })
        .collect()
}

/// The slots of a task: `resources.cpus`, at least 1, at most `jobs`.
fn slots(task: &Task, jobs: u32) -> u32 {
    task.resources
        .as_ref()
        .and_then(|r| r.cpus)
        .unwrap_or(1)
        .max(1)
        .min(jobs.max(1))
}

/// The first task that needs services and could never get a slot: the slots of the services it
/// needs directly, which they hold for as long as it waits, plus its own are more than `jobs`.
/// Returns the task's id, the ids of the services and the slots that are needed.
pub(super) fn starved(plan: &Plan, jobs: u32) -> Option<(String, Vec<String>, u32)> {
    let jobs = jobs.max(1);
    plan.tasks.iter().find_map(|task| {
        let services: Vec<&Task> = task
            .needs
            .iter()
            .filter_map(|need| plan.tasks.iter().find(|t| &t.id == need))
            .filter(|t| t.persistent == Some(true))
            .collect();
        if services.is_empty() {
            return None;
        }
        let needed: u32 = services
            .iter()
            .map(|s| slots(s, jobs))
            .sum::<u32>()
            .saturating_add(slots(task, jobs));
        (needed > jobs).then(|| {
            (
                task.id.clone(),
                services.iter().map(|s| s.id.clone()).collect(),
                needed,
            )
        })
    })
}
