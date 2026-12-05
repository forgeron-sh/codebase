//! The graph of the tasks: `needs` resolved to ids, cycles refused, the closure of targets
//! in a stable topological order.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use codebase_model::Workspace;
use codebase_model::contract::{
    BUILTIN_PREFIX, BUILTINS, Contract, Step, StepEntry, Workflow, WorkflowProblem,
};

use codebase_rules::when::WhenValues;

use crate::Repository;
use crate::codes;
use crate::reference::{Parsed, Selected, names as project_names, parse, select};
use crate::resolve::Resolved;
use crate::sources::Sources;
use crate::types::{
    Builtin, CycleStep, Edge, Error, Origin, Plan, PlanStep, SCHEMA, SkipReason, Task, WhenInputs,
    WorkflowStep,
};

mod instances;

/// A task, as the graph orders it: project, then name.
type Key = (String, String);

fn id(key: &Key) -> String {
    format!("{}#{}", key.0, key.1)
}

/// The `needs` entry an edge comes from: as written, and where.
#[derive(Clone)]
struct Entry {
    raw: String,
    origin: Option<Origin>,
}

/// The edges of every task, each with the `needs` entry it comes from.
struct Graph {
    needs: BTreeMap<Key, BTreeMap<Key, Entry>>,
}

/// The projects of the model, indexed once: by id and alias, and the direct dependency
/// projects of each by the project edges.
struct Projects<'w> {
    workspace: &'w Workspace,
    names: HashMap<&'w str, &'w str>,
    dependencies: HashMap<&'w str, BTreeSet<&'w str>>,
}

impl<'w> Projects<'w> {
    fn new(workspace: &'w Workspace) -> Self {
        let mut dependencies: HashMap<&str, BTreeSet<&str>> = HashMap::new();
        for edge in &workspace.edges {
            dependencies
                .entry(edge.from.as_str())
                .or_default()
                .insert(edge.to.as_str());
        }
        Self {
            workspace,
            names: project_names(&workspace.projects),
            dependencies,
        }
    }

    fn select(&self, left: &str) -> Selected {
        select(left, &self.workspace.projects, &self.names)
    }

    fn dependencies(&self, project: &str) -> impl Iterator<Item = &'w str> + '_ {
        self.dependencies
            .get(project)
            .into_iter()
            .flatten()
            .copied()
    }
}

/// Resolves the `needs` entry `raw` of the task `from`.
#[expect(
    clippy::result_large_err,
    reason = "the error is moved into the list of errors at once; a box would buy nothing"
)]
fn need(
    resolved: &Resolved<'_>,
    projects: &Projects<'_>,
    from: &Key,
    raw: &str,
    origin: Option<&Origin>,
) -> Result<Vec<Key>, Error> {
    let subject = format!("`{}` needs `{raw}`", id(from));
    let has = |project: &str, name: &str| {
        resolved
            .drafts
            .contains_key(&(project.to_owned(), name.to_owned()))
    };
    let unknown_task = |project: &str, name: &str| {
        Error::new(
            codes::UNKNOWN_TASK,
            format!("{subject}, and project `{project}` has no task `{name}`"),
            "a `needs` entry names a task that exists for the project it points at",
            format!(
                "give `{project}` a task `{name}` (a `for` that matches it, or `[project.\"{project}\".tasks.{name}]`), or correct the entry"
            ),
            origin.cloned(),
        )
    };
    match parse(raw) {
        Err(why) => Err(Error::new(
            codes::INVALID_REFERENCE,
            format!("{subject}, which is not a reference"),
            why,
            "write `name`, `project#name`, `selector#name` or `^name`",
            origin.cloned(),
        )),
        Ok(Parsed::Bare(name)) => {
            if has(&from.0, name) {
                Ok(vec![(from.0.clone(), name.to_owned())])
            } else {
                Err(unknown_task(&from.0, name))
            }
        }
        Ok(Parsed::Up(name)) => Ok(projects
            .dependencies(&from.0)
            .filter(|project| has(project, name))
            .map(|project| (project.to_owned(), name.to_owned()))
            .collect()),
        Ok(Parsed::Qualified(left, name)) => match projects.select(left) {
            Selected::Project(project) => {
                if has(&project, name) {
                    Ok(vec![(project, name.to_owned())])
                } else {
                    Err(unknown_task(&project, name))
                }
            }
            Selected::Projects(projects) => {
                let found: Vec<Key> = projects
                    .into_iter()
                    .filter(|project| has(project, name))
                    .map(|project| (project, name.to_owned()))
                    .collect();
                if found.is_empty() {
                    Err(Error::new(
                        codes::UNKNOWN_TASK,
                        format!("{subject}, and no project `{left}` selects has a task `{name}`"),
                        "a `needs` entry names a task that exists for at least one project it points at",
                        "correct the name of the task or the selector",
                        origin.cloned(),
                    ))
                } else {
                    Ok(found)
                }
            }
            Selected::UnknownProject => Err(Error::new(
                codes::UNKNOWN_PROJECT,
                format!("{subject}, and `{left}` is no project"),
                "`project#name` names a project by its path or one of its aliases",
                "correct the project: `codebase workspace` lists the projects and their aliases",
                origin.cloned(),
            )),
            Selected::Nothing => Err(Error::new(
                codes::NO_PROJECT_SELECTED,
                format!("{subject}, and the selector `{left}` matches no project"),
                "`selector#name` needs the task of every project the selector matches, and it matches none",
                "correct the selector (`codebase workspace` lists the projects, their kinds, tags and languages)",
                origin.cloned(),
            )),
            Selected::Invalid(why) => Err(Error::new(
                codes::INVALID_REFERENCE,
                format!("{subject}, and `{left}` is not a selector: {why}"),
                "the left side of `selector#name` is a selector: `kind:`, `lang:`, `tag:`, `path:`, combined with `&`, `|`, `!`",
                "correct the selector",
                origin.cloned(),
            )),
        },
    }
}

/// Resolves every `needs` entry of every task.
fn graph(resolved: &Resolved<'_>, projects: &Projects<'_>, errors: &mut Vec<Error>) -> Graph {
    let mut needs: BTreeMap<Key, BTreeMap<Key, Entry>> = BTreeMap::new();
    for (key, draft) in &resolved.drafts {
        let edges = needs.entry(key.clone()).or_default();
        for raw in &draft.needs {
            let origin = resolved.sources.entry(&draft.needs_scope, "needs", raw);
            match need(resolved, projects, key, raw, origin.as_ref()) {
                Ok(targets) => {
                    for target in targets {
                        edges.entry(target).or_insert_with(|| Entry {
                            raw: raw.clone(),
                            origin: origin.clone(),
                        });
                    }
                }
                Err(error) => errors.push(error),
            }
        }
    }
    Graph { needs }
}

/// The tasks with their `needs` as ids.
fn finish(resolved: Resolved<'_>, graph: &Graph) -> BTreeMap<Key, Task> {
    resolved
        .drafts
        .into_iter()
        .map(|(key, draft)| {
            let mut task = draft.task;
            task.needs = graph
                .needs
                .get(&key)
                .map(|edges| edges.keys().map(id).collect())
                .unwrap_or_default();
            (key, task)
        })
        .collect()
}

/// The names of the tasks of the repository, for a message.
fn names(resolved: &Resolved<'_>) -> String {
    let names: BTreeSet<&str> = resolved.drafts.keys().map(|(_, n)| n.as_str()).collect();
    if names.is_empty() {
        "the repository has no task".to_owned()
    } else {
        let listed: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        format!("the tasks are {}", listed.join(", "))
    }
}

/// The tasks in an order where each comes after every task it needs, ties broken by project
/// then name; the tasks left out are those on a cycle, or that need one.
fn order(graph: &Graph, nodes: &BTreeSet<Key>) -> Vec<Key> {
    let mut waiting: BTreeMap<&Key, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&Key, Vec<&Key>> = BTreeMap::new();
    for node in nodes {
        let needs: Vec<&Key> = graph
            .needs
            .get(node)
            .map(|edges| edges.keys().filter(|to| nodes.contains(*to)).collect())
            .unwrap_or_default();
        waiting.insert(node, needs.len());
        for to in needs {
            dependents.entry(to).or_default().push(node);
        }
    }
    let mut ready: BTreeSet<&Key> = waiting
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(node, _)| *node)
        .collect();
    let mut out = Vec::new();
    while let Some(node) = ready.pop_first() {
        out.push(node.clone());
        for dependent in dependents.get(node).into_iter().flatten() {
            if let Some(count) = waiting.get_mut(*dependent) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    ready.insert(dependent);
                }
            }
        }
    }
    out
}

/// The shortest path from `start` back to itself through `within`, both ends included;
/// empty when there is none.
fn cycle_from(graph: &Graph, start: &Key, within: &BTreeSet<Key>) -> Vec<Key> {
    let mut parent: BTreeMap<&Key, &Key> = BTreeMap::new();
    let mut queue: VecDeque<&Key> = VecDeque::new();
    queue.push_back(start);
    while let Some(node) = queue.pop_front() {
        for to in graph.needs.get(node).into_iter().flat_map(BTreeMap::keys) {
            if to == start {
                let mut path = vec![node.clone()];
                let mut at = node;
                while at != start {
                    match parent.get(at) {
                        Some(previous) => {
                            at = previous;
                            path.push(at.clone());
                        }
                        None => break,
                    }
                }
                path.reverse();
                path.push(start.clone());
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

/// The tasks `from` reaches over `needs`, `from` included.
fn closure(graph: &Graph, from: impl IntoIterator<Item = Key>) -> BTreeSet<Key> {
    let mut seen = BTreeSet::new();
    let mut stack: Vec<Key> = from.into_iter().collect();
    while let Some(node) = stack.pop() {
        if let Some(edges) = graph.needs.get(&node) {
            stack.extend(edges.keys().filter(|k| !seen.contains(*k)).cloned());
        }
        seen.insert(node);
    }
    seen
}

/// One error for every cycle: for each task left out of the order, smallest first, the
/// shortest cycle through it, unless a cycle already reported holds it.
fn cycles(graph: &Graph, nodes: &BTreeSet<Key>, errors: &mut Vec<Error>) {
    let ordered: BTreeSet<Key> = order(graph, nodes).into_iter().collect();
    let left: BTreeSet<Key> = nodes.difference(&ordered).cloned().collect();
    let mut reported: BTreeSet<Key> = BTreeSet::new();
    for start in &left {
        if reported.contains(start) {
            continue;
        }
        let path = cycle_from(graph, start, &left);
        if path.is_empty() {
            continue;
        }
        // Every task on a cycle with `start` is reported with it: the tasks it reaches that
        // reach it back.
        for node in closure(graph, [start.clone()]) {
            if closure(graph, [node.clone()]).contains(start) {
                reported.insert(node);
            }
        }
        let steps: Vec<CycleStep> = path
            .windows(2)
            .filter_map(|pair| match pair {
                [from, to] => {
                    let entry = graph.needs.get(from).and_then(|edges| edges.get(to));
                    Some(CycleStep {
                        task: id(from),
                        needs: id(to),
                        entry: entry.map(|e| e.raw.clone()).unwrap_or_default(),
                        origin: entry.and_then(|e| e.origin.clone()),
                    })
                }
                _ => None,
            })
            .collect();
        let shown: Vec<String> = path.iter().map(id).collect();
        let mut error = Error::new(
            codes::CYCLE,
            format!("tasks need each other in a cycle: {}", shown.join(" -> ")),
            "a task runs after every task it needs, so tasks that need each other in a cycle can never run",
            "remove one of these `needs` entries, or move the work they share into a task that none of them needs",
            steps.first().and_then(|step| step.origin.clone()),
        );
        error.cycle = steps;
        errors.push(error);
    }
}

/// The tasks a target selects.
#[expect(
    clippy::result_large_err,
    reason = "the error is moved into the list of errors at once; a box would buy nothing"
)]
fn target(resolved: &Resolved<'_>, projects: &Projects<'_>, text: &str) -> Result<Vec<Key>, Error> {
    let empty = |why: String| {
        Error::new(
            codes::EMPTY_TARGET,
            format!(
                "target `{text}` selects no task: {why}; {}",
                names(resolved)
            ),
            "a target is `name` (every project that has the task), `project#name` or `selector#name`",
            "name one of the tasks above, or give the projects you meant a task of that name",
            None,
        )
    };
    let having = |projects: Vec<String>, name: &str| -> Vec<Key> {
        projects
            .into_iter()
            .map(|project| (project, name.to_owned()))
            .filter(|key| resolved.drafts.contains_key(key))
            .collect()
    };
    match parse(text) {
        Err(why) => Err(Error::new(
            codes::INVALID_REFERENCE,
            format!("target `{text}` is not a target"),
            why,
            "write `name`, `project#name` or `selector#name`",
            None,
        )),
        Ok(Parsed::Up(_)) => Err(Error::new(
            codes::INVALID_REFERENCE,
            format!("target `{text}` is not a target: `^` belongs to `needs`"),
            "`^name` means the task of the dependency projects of a task's own project, and a target has none",
            "write `name`, `project#name` or `selector#name`",
            None,
        )),
        Ok(Parsed::Bare(name)) => {
            let found: Vec<Key> = resolved
                .drafts
                .keys()
                .filter(|(_, n)| n == name)
                .cloned()
                .collect();
            if found.is_empty() {
                Err(empty(format!("no project has a task `{name}`")))
            } else {
                Ok(found)
            }
        }
        Ok(Parsed::Qualified(left, name)) => match projects.select(left) {
            Selected::Project(project) => {
                let found = having(vec![project.clone()], name);
                if found.is_empty() {
                    Err(empty(format!("project `{project}` has no task `{name}`")))
                } else {
                    Ok(found)
                }
            }
            Selected::Projects(projects) => {
                let found = having(projects, name);
                if found.is_empty() {
                    Err(empty(format!(
                        "no project that `{left}` selects has a task `{name}`"
                    )))
                } else {
                    Ok(found)
                }
            }
            Selected::UnknownProject => Err(Error::new(
                codes::UNKNOWN_PROJECT,
                format!("target `{text}` names `{left}`, which is no project"),
                "`project#name` names a project by its path or one of its aliases",
                "correct the project: `codebase workspace` lists the projects and their aliases",
                None,
            )),
            Selected::Nothing => Err(Error::new(
                codes::NO_PROJECT_SELECTED,
                format!("target `{text}`: the selector `{left}` matches no project"),
                "`selector#name` selects the task of every project the selector matches, and it matches none",
                "correct the selector: `codebase workspace` lists the projects, their kinds, tags and languages",
                None,
            )),
            Selected::Invalid(why) => Err(Error::new(
                codes::INVALID_REFERENCE,
                format!("target `{text}`: `{left}` is not a selector: {why}"),
                "the left side of `selector#name` is a selector: `kind:`, `lang:`, `tag:`, `path:`, combined with `&`, `|`, `!`",
                "correct the selector",
                None,
            )),
        },
    }
}

/// The graph of the repository, checked: every `needs` entry resolved, no cycle.
fn checked(projects: &Projects<'_>, resolved: &Resolved<'_>) -> (Graph, Vec<Error>) {
    let mut errors = resolved.errors.clone();
    let graph = graph(resolved, projects, &mut errors);
    let nodes: BTreeSet<Key> = resolved.drafts.keys().cloned().collect();
    cycles(&graph, &nodes, &mut errors);
    long_running(resolved, &graph, &mut errors);
    (graph, errors)
}

/// Where a task states `field`, or else where it is defined.
fn stated(task: &Task, field: &str) -> Option<Origin> {
    task.provenance
        .get(field)
        .and_then(|origins| origins.last())
        .or_else(|| task.defined.last())
        .cloned()
}

/// The checks of persistent and interactive tasks (MIS-0120, DEC-0080), for every task of the
/// plan that is built, once its `needs` are resolved: `ready_when` only on a persistent task
/// and well formed, a persistent task with no `retries` or `timeout`, a persistent task that
/// is needed has a `ready_when`, an interactive task needs no persistent task.
fn long_running(resolved: &Resolved<'_>, graph: &Graph, errors: &mut Vec<Error>) {
    let persistent = |key: &Key| {
        resolved
            .drafts
            .get(key)
            .is_some_and(|draft| draft.task.persistent == Some(true))
    };
    for (key, draft) in &resolved.drafts {
        let task = &draft.task;
        let this = id(key);
        if let Some(ready) = &task.ready_when {
            if task.persistent != Some(true) {
                errors.push(Error::new(
                    codes::READY_WHEN_NOT_PERSISTENT,
                    format!("task `{this}` has `ready_when` but is not persistent"),
                    "`ready_when` says when a service is ready; a task that ends by itself is ready when it has passed",
                    format!(
                        "add `persistent = true` to `{}` in `[tasks.{}]` or `[project.\"{}\".tasks.{}]`, or remove `ready_when`",
                        task.name, task.name, task.project, task.name
                    ),
                    stated(task, "ready_when"),
                ));
            }
            for problem in ready.problems() {
                errors.push(Error::new(
                    codes::READY_WHEN_INVALID,
                    format!("task `{this}`: {}", problem.what),
                    "`ready_when` is read by the scheduler, which needs at least one probe it can run, with values in range",
                    problem.fix,
                    stated(task, "ready_when"),
                ));
            }
        }
        if task.persistent == Some(true) && (task.retries.is_some() || task.timeout.is_some()) {
            let keys: Vec<&str> = [
                task.retries.map(|_| "`retries`"),
                task.timeout.as_ref().map(|_| "`timeout`"),
            ]
            .into_iter()
            .flatten()
            .collect();
            let field = if task.retries.is_some() {
                "retries"
            } else {
                "timeout"
            };
            errors.push(Error::new(
                codes::PERSISTENT_WITH_RETRIES_OR_TIMEOUT,
                format!(
                    "persistent task `{this}` has {}",
                    keys.join(" and ")
                ),
                "a service does not end by itself, so a timeout would kill it and a retry would restart it; the time it has to be ready is `ready_when.timeout`",
                "remove `retries` and `timeout` from the task, and set `ready_when.timeout` for the time it has to be ready",
                stated(task, field),
            ));
        }
        for (target, entry) in graph.needs.get(key).into_iter().flatten() {
            let Some(needed) = resolved.drafts.get(target) else {
                continue;
            };
            if needed.task.persistent == Some(true) && needed.task.ready_when.is_none() {
                let service = id(target);
                errors.push(Error::new(
                    codes::NEEDS_PERSISTENT_WITHOUT_READY,
                    format!(
                        "task `{this}` needs `{}`, which is persistent and has no `ready_when`",
                        service
                    ),
                    "a task that needs a service starts when the service is ready; with no `ready_when` the service is ready as soon as it starts, and the race is not hidden",
                    format!(
                        "give `{service}` a `ready_when`, such as `ready_when = {{ port = 3000 }}`, or remove the `needs` entry"
                    ),
                    entry.origin.clone().or_else(|| stated(task, "needs")),
                ));
            }
        }
        if task.interactive == Some(true) {
            let services: Vec<String> = closure(graph, [key.clone()])
                .iter()
                .filter(|other| *other != key && persistent(other))
                .map(id)
                .collect();
            if !services.is_empty() {
                let listed: Vec<String> = services.iter().map(|s| format!("`{s}`")).collect();
                errors.push(Error::new(
                    codes::INTERACTIVE_NEEDS_PERSISTENT,
                    format!(
                        "interactive task `{this}` needs, directly or not, persistent {}",
                        listed.join(", ")
                    ),
                    "an interactive task owns the terminal, and a service it needs would write to the same terminal",
                    "remove `interactive = true`, or stop the task from needing the service, and run the service in another terminal",
                    stated(task, "interactive"),
                ));
            }
        }
    }
}

/// The tasks in the order of a plan of all of them: each after every task it needs, ties by
/// project then name.
pub(crate) fn order_of(tasks: &[Task]) -> Vec<String> {
    let key = |text: &str| -> Key {
        let (project, name) = text.rsplit_once('#').unwrap_or((text, ""));
        (project.to_owned(), name.to_owned())
    };
    let mut needs: BTreeMap<Key, BTreeMap<Key, Entry>> = BTreeMap::new();
    for task in tasks {
        let edges = needs
            .entry((task.project.clone(), task.name.clone()))
            .or_default();
        for need in &task.needs {
            edges.insert(
                key(need),
                Entry {
                    raw: String::new(),
                    origin: None,
                },
            );
        }
    }
    let graph = Graph { needs };
    let nodes: BTreeSet<Key> = graph.needs.keys().cloned().collect();
    order(&graph, &nodes).iter().map(id).collect()
}

pub(crate) fn check(
    repository: &Repository<'_>,
    resolved: Resolved<'_>,
) -> Result<Vec<Task>, Vec<Error>> {
    let (graph, errors) = checked(&Projects::new(repository.workspace), &resolved);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(finish(resolved, &graph).into_values().collect())
}

/// The problems of the workflows of the merged contract `contract`, as the contract refuses
/// them in one text (CBK-0539), each where `sources` write it: a layer and the repository may
/// each be valid alone. The one implementation, for `codebase plan` and for the loading of the
/// contract that `codebase check` shares ([`crate::workflow_errors`]).
pub(crate) fn workflow_errors(
    contract: &Contract,
    problems: Vec<WorkflowProblem>,
    sources: &Sources<'_>,
) -> Vec<Error> {
    // The lines of the steps of a workflow, found once for all its problems.
    let mut lines: HashMap<String, Vec<Option<Origin>>> = HashMap::new();
    problems
        .into_iter()
        .map(|problem| {
            let origin = match problem.step {
                None => sources.workflow(&problem.workflow),
                Some(index) => lines
                    .entry(problem.workflow.clone())
                    .or_insert_with(|| {
                        contract
                            .workflows
                            .get(&problem.workflow)
                            .map(|w| sources.steps(&problem.workflow, &w.steps))
                            .unwrap_or_default()
                    })
                    .get(index)
                    .cloned()
                    .flatten(),
            };
            Error::new(problem.code, problem.what, problem.why, problem.fix, origin)
        })
        .collect()
}

/// A step of a planned workflow, before `--affected` and the order.
#[derive(Clone)]
struct StepNode {
    workflow: String,
    id: String,
    position: u32,
    targets: Vec<String>,
    needs: Vec<String>,
    gate: bool,
    /// The tasks its targets select, each once.
    keys: BTreeSet<Key>,
    /// The built-in steps its targets name.
    builtins: BTreeSet<String>,
    /// For each task or built-in, the first target of the step that selects it.
    selected_by: BTreeMap<Key, String>,
    origin: Option<Origin>,
    /// For an instance of a matrix step: the value of each axis.
    matrix: BTreeMap<String, String>,
    /// The `when` of the step and what it gave for this instance (MIS-0051).
    when: Option<String>,
    when_value: Option<bool>,
    when_inputs: Option<WhenInputs>,
    /// Why the instance is skipped before any task starts.
    reason: Option<SkipReason>,
}

/// What the targets select: the tasks, each with the workflow steps that select it, and the
/// built-in steps.
#[derive(Default)]
struct Selection {
    roots: BTreeSet<Key>,
    steps: BTreeMap<Key, BTreeSet<WorkflowStep>>,
    builtins: BTreeMap<String, BTreeSet<WorkflowStep>>,
    /// The steps of the planned workflows that have a table step or a `needs`, each workflow
    /// once, its steps after the steps they need.
    nodes: Vec<StepNode>,
    /// The workflows already selected: a workflow named twice is selected once.
    selected: BTreeSet<String>,
    /// The task instances of the matrix steps: each with the task it is an instance of and its
    /// literal axes (MIS-0051).
    instances: BTreeMap<Key, (Key, BTreeMap<String, String>)>,
}

/// Whether a workflow is a graph of steps: a table step or a `needs`. A list of strings is
/// not, and is planned as before (MIS-0050).
fn is_graph(workflow: &Workflow) -> bool {
    workflow
        .steps
        .iter()
        .any(|step| !step.is_text() || !step.needs().is_empty())
}

/// The steps of the workflows of strings among the targets of `plan` (MIS-0060, DEC-0057 3):
/// each workflow once, in the order of the targets, each step once (a string written twice is
/// one step), in the order written, with the tasks the plan selected for it. The plan writes
/// what each string selects in `workflow_steps` of its tasks and built-in steps, when it
/// selects the targets of the workflow ([`select_target`]); this reads that selection, so a
/// string's check holds exactly the tasks the plan selected for it, and a task two strings
/// select is in both. A step none of whose tasks is in the plan (`--affected`) has no task.
/// Nothing of this is in the plan's JSON: the run reports these steps as checks only when asked.
#[must_use]
pub fn string_steps(plan: &Plan, contract: &Contract) -> Vec<PlanStep> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut out = Vec::new();
    for target in &plan.targets {
        let Some(workflow) = contract.workflows.get(target) else {
            continue;
        };
        if is_graph(workflow) || !seen.insert(target.as_str()) {
            continue;
        }
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for (index, entry) in workflow.steps.iter().enumerate() {
            let text = entry.id();
            if !ids.insert(text) {
                continue;
            }
            let of = |steps: &[WorkflowStep]| {
                steps
                    .iter()
                    .any(|step| &step.workflow == target && step.step == text)
            };
            let tasks: Vec<String> = plan
                .builtins
                .iter()
                .filter(|builtin| of(&builtin.workflow_steps))
                .map(|builtin| builtin.id.clone())
                .chain(
                    plan.tasks
                        .iter()
                        .filter(|task| of(&task.workflow_steps))
                        .map(|task| task.id.clone()),
                )
                .collect();
            out.push(PlanStep {
                workflow: target.clone(),
                id: text.to_owned(),
                position: u32::try_from(index + 1).unwrap_or(u32::MAX),
                targets: vec![text.to_owned()],
                needs: Vec::new(),
                gate: false,
                not_affected: tasks.is_empty(),
                tasks,
                matrix: BTreeMap::new(),
                when: None,
                when_value: None,
                when_inputs: None,
                reason: None,
                origin: None,
            });
        }
    }
    out
}

/// The steps in an order where each comes after the steps it needs, ties by position; steps
/// that need an id the workflow lacks (reported already) or that are on a cycle (reported
/// already) are put last, in their order.
fn topological(nodes: Vec<StepNode>) -> Vec<StepNode> {
    let mut by_id: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        by_id.entry(node.id.as_str()).or_insert(index);
    }
    let mut waiting: Vec<usize> = nodes
        .iter()
        .map(|node| {
            node.needs
                .iter()
                .filter(|need| by_id.contains_key(need.as_str()))
                .count()
        })
        .collect();
    let mut dependants: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        for need in &node.needs {
            if let Some(&to) = by_id.get(need.as_str())
                && let Some(list) = dependants.get_mut(to)
            {
                list.push(index);
            }
        }
    }
    let mut ready: BTreeSet<usize> = waiting
        .iter()
        .enumerate()
        .filter(|(_, count)| **count == 0)
        .map(|(index, _)| index)
        .collect();
    let mut order: Vec<usize> = Vec::with_capacity(nodes.len());
    while let Some(index) = ready.pop_first() {
        order.push(index);
        for &dependant in dependants.get(index).into_iter().flatten() {
            if let Some(count) = waiting.get_mut(dependant) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    ready.insert(dependant);
                }
            }
        }
    }
    let placed: BTreeSet<usize> = order.iter().copied().collect();
    order.extend((0..nodes.len()).filter(|index| !placed.contains(index)));
    let mut slots: Vec<Option<StepNode>> = nodes.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|index| slots.get_mut(index).and_then(Option::take))
        .collect()
}

/// Adds what the target `text` selects: a workflow's steps, or the tasks of a target.
fn select_target(
    repository: &Repository<'_>,
    resolved: &Resolved<'_>,
    projects: &Projects<'_>,
    text: &str,
    eval: &instances::Eval<'_>,
    selection: &mut Selection,
    errors: &mut Vec<Error>,
) {
    let Some(workflow) = repository.contract.workflows.get(text) else {
        match target(resolved, projects, text) {
            Ok(found) => selection.roots.extend(found),
            Err(error) => errors.push(error),
        }
        return;
    };
    // A workflow named twice among the targets is the same steps.
    let graph = is_graph(workflow);
    if graph && !selection.selected.insert(text.to_owned()) {
        return;
    }
    // The lines of the steps, found once: at the first step that fails, or for the steps of a
    // graph.
    let mut lines: Option<Vec<Option<Origin>>> = None;
    let mut nodes: Vec<StepNode> = Vec::new();
    // The ids of the instances of each step that has a `matrix` or a `when`, in order.
    let mut expanded: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (index, entry) in workflow.steps.iter().enumerate() {
        // A step with a `matrix` or a `when` selects its tasks through its instances.
        let table = match entry {
            StepEntry::Table(table) if table.matrix.is_some() || table.when.is_some() => {
                Some(table)
            }
            StepEntry::Table(_) | StepEntry::Text(_) => None,
        };
        let at = WorkflowStep {
            workflow: text.to_owned(),
            position: u32::try_from(index + 1).unwrap_or(u32::MAX),
            step: entry.id().to_owned(),
        };
        let node = if graph && !nodes.iter().any(|node| node.id == entry.id()) {
            let origin = lines
                .get_or_insert_with(|| resolved.sources.steps(text, &workflow.steps))
                .get(index)
                .cloned()
                .flatten();
            nodes.push(StepNode {
                workflow: text.to_owned(),
                id: entry.id().to_owned(),
                position: at.position,
                targets: entry.targets().iter().map(|t| (*t).to_owned()).collect(),
                needs: unique(entry.needs()),
                gate: entry.is_gate(),
                keys: BTreeSet::new(),
                builtins: BTreeSet::new(),
                selected_by: BTreeMap::new(),
                origin,
                matrix: BTreeMap::new(),
                when: None,
                when_value: None,
                when_inputs: None,
                reason: None,
            });
            nodes.last_mut()
        } else {
            nodes.iter_mut().find(|node| node.id == entry.id())
        };
        let mut node = node;
        for step in entry.targets() {
            match Step::of(step) {
                Step::Builtin(name) => {
                    // A built-in that is not one is a problem of the contract, reported
                    // already.
                    if BUILTINS.contains(&name) {
                        let id = format!("{BUILTIN_PREFIX}{name}");
                        if table.is_none() {
                            selection
                                .builtins
                                .entry(id.clone())
                                .or_default()
                                .insert(at.clone());
                        }
                        if let Some(node) = node.as_deref_mut() {
                            node.builtins.insert(id);
                        }
                    }
                }
                // A step that names a workflow is a problem of the contract, reported
                // already.
                Step::Target(step) if repository.contract.workflows.contains_key(step) => {}
                // An empty target is a problem of the contract, reported already.
                Step::Target("") => {}
                Step::Target(step) => match target(resolved, projects, step) {
                    Ok(found) => {
                        for key in found {
                            if table.is_none() {
                                selection
                                    .steps
                                    .entry(key.clone())
                                    .or_default()
                                    .insert(at.clone());
                                selection.roots.insert(key.clone());
                            }
                            if let Some(node) = node.as_deref_mut() {
                                node.selected_by
                                    .entry(key.clone())
                                    .or_insert_with(|| step.to_owned());
                                node.keys.insert(key);
                            }
                        }
                    }
                    Err(mut error) => {
                        error.what = format!(
                            "workflow `{text}`, step {} (`{}`): {}",
                            at.position,
                            entry.id(),
                            error.what
                        );
                        error.origin = lines
                            .get_or_insert_with(|| resolved.sources.steps(text, &workflow.steps))
                            .get(index)
                            .cloned()
                            .flatten();
                        errors.push(error);
                    }
                },
            }
        }
        if let Some(table) = table
            && let Some(position) = nodes.iter().position(|node| node.id == entry.id())
        {
            let base = nodes.remove(position);
            let made = instances::expand(base, table, (projects, eval), selection, errors);
            expanded.insert(
                entry.id().to_owned(),
                made.iter().map(|node| node.id.clone()).collect(),
            );
            nodes.splice(position..position, made);
        }
    }
    // A step that needs a step with instances waits for every one of them.
    if !expanded.is_empty() {
        for node in &mut nodes {
            if node.needs.iter().any(|need| expanded.contains_key(need)) {
                node.needs = node
                    .needs
                    .iter()
                    .flat_map(|need| {
                        expanded
                            .get(need)
                            .cloned()
                            .unwrap_or_else(|| vec![need.clone()])
                    })
                    .collect();
            }
        }
    }
    selection.nodes.extend(topological(nodes));
}

/// `list` without its repeats, in order.
fn unique(list: &[String]) -> Vec<String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    list.iter()
        .filter(|item| seen.insert(item.as_str()))
        .cloned()
        .collect()
}

/// A node of the graph of tasks and steps, for the cycles that go through both.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Task(Key),
    Step(usize),
}

/// What a node waits for, and the entry that says so.
struct Wait {
    to: Node,
    entry: String,
    origin: Option<Origin>,
}

/// The name of a node in a message.
fn shown(node: &Node, steps: &[StepNode]) -> String {
    match node {
        Node::Task((project, name)) if project.is_empty() => name.clone(),
        Node::Task(key) => id(key),
        Node::Step(index) => steps.get(*index).map_or_else(String::new, |step| {
            format!("step {}/{}", step.workflow, step.id)
        }),
    }
}

/// The cycles that go through steps (DEC-0057 8): each task waits for the steps its step needs,
/// and a step for its tasks (or, with none, for the steps it needs). One error for each cycle,
/// naming each task or step and the entry that makes it wait for the next. Cycles among tasks
/// alone are reported by [`cycles`].
fn step_cycles(graph: &Graph, nodes: &BTreeSet<Key>, steps: &[StepNode], errors: &mut Vec<Error>) {
    let index: BTreeMap<(&str, &str), usize> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| ((step.workflow.as_str(), step.id.as_str()), i))
        .collect();
    let member = |step: &StepNode| -> Vec<Key> {
        step.builtins
            .iter()
            .map(|builtin| (String::new(), builtin.clone()))
            .chain(step.keys.iter().cloned())
            .collect()
    };
    let mut waits: BTreeMap<Node, Vec<Wait>> = BTreeMap::new();
    for key in nodes {
        let entry = waits.entry(Node::Task(key.clone())).or_default();
        for (to, via) in graph.needs.get(key).into_iter().flatten() {
            if nodes.contains(to) {
                entry.push(Wait {
                    to: Node::Task(to.clone()),
                    entry: via.raw.clone(),
                    origin: via.origin.clone(),
                });
            }
        }
    }
    for (at, step) in steps.iter().enumerate() {
        let tasks = member(step);
        let needed: Vec<(usize, &String)> = step
            .needs
            .iter()
            .filter_map(|need| {
                index
                    .get(&(step.workflow.as_str(), need.as_str()))
                    .map(|to| (*to, need))
            })
            .collect();
        if tasks.is_empty() {
            // A gate, or a step no task of which is affected: it ends when the steps it needs
            // have.
            let entry = waits.entry(Node::Step(at)).or_default();
            for (to, need) in &needed {
                entry.push(Wait {
                    to: Node::Step(*to),
                    entry: format!("needs = [\"{need}\"]"),
                    origin: step.origin.clone(),
                });
            }
            continue;
        }
        let ends = waits.entry(Node::Step(at)).or_default();
        for key in &tasks {
            ends.push(Wait {
                to: Node::Task(key.clone()),
                entry: step
                    .selected_by
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| key.1.clone()),
                origin: step.origin.clone(),
            });
        }
        for key in tasks {
            let entry = waits.entry(Node::Task(key)).or_default();
            for (to, need) in &needed {
                entry.push(Wait {
                    to: Node::Step(*to),
                    entry: format!("needs = [\"{need}\"] of step {}/{}", step.workflow, step.id),
                    origin: step.origin.clone(),
                });
            }
        }
    }
    // Kahn: what is left is on a cycle or needs one.
    let mut count: BTreeMap<&Node, usize> = waits.iter().map(|(n, w)| (n, w.len())).collect();
    let mut dependants: BTreeMap<&Node, Vec<&Node>> = BTreeMap::new();
    for (node, list) in &waits {
        for wait in list {
            dependants.entry(&wait.to).or_default().push(node);
        }
    }
    let mut ready: Vec<&Node> = count
        .iter()
        .filter(|(_, c)| **c == 0)
        .map(|(n, _)| *n)
        .collect();
    let mut done: BTreeSet<&Node> = BTreeSet::new();
    while let Some(node) = ready.pop() {
        done.insert(node);
        for dependant in dependants.get(node).into_iter().flatten() {
            if let Some(c) = count.get_mut(dependant) {
                *c = c.saturating_sub(1);
                if *c == 0 {
                    ready.push(dependant);
                }
            }
        }
    }
    let left: BTreeSet<&Node> = waits.keys().filter(|n| !done.contains(n)).collect();
    let reach = |from: &Node| -> BTreeSet<Node> {
        let mut seen: BTreeSet<Node> = BTreeSet::new();
        let mut stack = vec![from.clone()];
        while let Some(node) = stack.pop() {
            for wait in waits.get(&node).into_iter().flatten() {
                if left.contains(&wait.to) && seen.insert(wait.to.clone()) {
                    stack.push(wait.to.clone());
                }
            }
        }
        seen
    };
    let mut reported: BTreeSet<Node> = BTreeSet::new();
    for start in &left {
        if reported.contains(*start) {
            continue;
        }
        let Some(path) = shortest(&waits, start, &left) else {
            continue;
        };
        let ahead = reach(start);
        for node in &left {
            if node == start || (ahead.contains(*node) && reach(node).contains(*start)) {
                reported.insert((*node).clone());
            }
        }
        let cycle: Vec<CycleStep> = path
            .windows(2)
            .filter_map(|pair| match pair {
                [from, to] => {
                    let wait = waits
                        .get(from)
                        .and_then(|list| list.iter().find(|w| &w.to == to));
                    Some(CycleStep {
                        task: shown(from, steps),
                        needs: shown(to, steps),
                        entry: wait.map(|w| w.entry.clone()).unwrap_or_default(),
                        origin: wait.and_then(|w| w.origin.clone()),
                    })
                }
                _ => None,
            })
            .collect();
        let names: Vec<String> = path.iter().map(|node| shown(node, steps)).collect();
        let mut error = Error::new(
            codes::CYCLE,
            format!(
                "tasks and steps wait for each other in a cycle: {}",
                names.join(" -> ")
            ),
            "a task runs after the tasks it needs and after the steps its step needs, and a step ends after its tasks, so a cycle through them can never start",
            "remove one of these entries (a task's `needs`, a step's `needs`), or move the task to a step that does not wait for the one that needs it",
            cycle.first().and_then(|step| step.origin.clone()),
        );
        error.cycle = cycle;
        errors.push(error);
    }
}

/// The shortest path from `start` back to itself within `within`, both ends included.
fn shortest(
    waits: &BTreeMap<Node, Vec<Wait>>,
    start: &Node,
    within: &BTreeSet<&Node>,
) -> Option<Vec<Node>> {
    let mut parent: BTreeMap<&Node, &Node> = BTreeMap::new();
    let mut queue: VecDeque<&Node> = VecDeque::new();
    queue.push_back(start);
    while let Some(node) = queue.pop_front() {
        for wait in waits.get(node).into_iter().flatten() {
            if &wait.to == start {
                let mut path = vec![node.clone()];
                let mut at = node;
                while at != start {
                    let previous = parent.get(at)?;
                    at = previous;
                    path.push(at.clone());
                }
                path.reverse();
                path.push(start.clone());
                return Some(path);
            }
            if within.contains(&wait.to) && !parent.contains_key(&wait.to) {
                parent.insert(&wait.to, node);
                queue.push_back(&wait.to);
            }
        }
    }
    None
}

/// The steps of the plan: each with its tasks (the built-ins first, then the tasks in the order
/// of the plan), kept in the order of `nodes`.
fn plan_steps(nodes: Vec<StepNode>, position: &BTreeMap<&Key, usize>) -> Vec<PlanStep> {
    nodes
        .into_iter()
        .map(|node| {
            let mut keys: Vec<&Key> = node.keys.iter().collect();
            keys.sort_by_key(|key| position.get(key).copied().unwrap_or(usize::MAX));
            let tasks: Vec<String> = node
                .builtins
                .iter()
                .cloned()
                .chain(keys.into_iter().map(id))
                .collect();
            PlanStep {
                workflow: node.workflow,
                not_affected: !node.gate && tasks.is_empty() && node.reason.is_none(),
                id: node.id,
                position: node.position,
                targets: node.targets,
                needs: node.needs,
                gate: node.gate,
                tasks,
                matrix: node.matrix,
                when: node.when,
                when_value: node.when_value,
                when_inputs: node.when_inputs,
                reason: node.reason,
                origin: node.origin,
            }
        })
        .collect()
}

/// What `--affected` keeps of what the targets select (MIS-0039).
pub(crate) struct Keep<'k> {
    /// The ids of the affected tasks: the others are no roots.
    pub(crate) affected: &'k BTreeSet<String>,
    /// Whether the built-in steps stay: at least one path changed.
    pub(crate) builtins: bool,
}

pub(crate) fn plan(
    repository: &Repository<'_>,
    mut resolved: Resolved<'_>,
    targets: &[&str],
    keep: Option<&Keep<'_>>,
    (values, total): (&WhenValues, std::time::Duration),
) -> Result<Plan, Vec<Error>> {
    let projects = Projects::new(repository.workspace);
    let (mut graph, mut errors) = checked(&projects, &resolved);
    errors.extend(workflow_errors(
        repository.contract,
        crate::merged_problems(repository.contract),
        &resolved.sources,
    ));
    let mut selection = Selection::default();
    let started = std::time::Instant::now();
    let eval = instances::Eval {
        values,
        affected: keep.map(|keep| keep.affected),
        until: started.checked_add(total).unwrap_or(started),
        total,
        stopped: std::cell::Cell::new(false),
    };
    for text in targets {
        select_target(
            repository,
            &resolved,
            &projects,
            text,
            &eval,
            &mut selection,
            &mut errors,
        );
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let Selection {
        mut roots,
        mut steps,
        mut builtins,
        nodes: mut step_nodes,
        instances: task_instances,
        ..
    } = selection;
    // A task instance is a task of its own in the graph, that needs what the task it is an
    // instance of needs (the tasks it needs are not multiplied).
    for (instance, (base, literal)) in &task_instances {
        instances::add(&mut resolved, &mut graph, instance, base, literal);
    }
    // An instance is as affected as the task it is an instance of.
    let affected_id = |key: &Key| -> String {
        task_instances
            .get(key)
            .map_or_else(|| id(key), |(base, _)| id(base))
    };
    if let Some(keep) = keep {
        roots.retain(|key| keep.affected.contains(&affected_id(key)));
        if !keep.builtins {
            builtins.clear();
        }
        for step in &mut step_nodes {
            step.keys
                .retain(|key| keep.affected.contains(&affected_id(key)));
            if !keep.builtins {
                step.builtins.clear();
            }
        }
    }
    let nodes = closure(&graph, roots);
    if !step_nodes.is_empty() {
        step_cycles(&graph, &nodes, &step_nodes, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
    }
    let ordered = order(&graph, &nodes);
    let position: BTreeMap<&Key, usize> = ordered.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let plan_steps = plan_steps(step_nodes, &position);
    let mut tasks = finish(resolved, &graph);
    let mut edges = Vec::new();
    for key in &ordered {
        let mut needed: Vec<&Key> = graph
            .needs
            .get(key)
            .map(|e| e.keys().collect())
            .unwrap_or_default();
        needed.sort_by_key(|to| position.get(*to).copied().unwrap_or(usize::MAX));
        edges.extend(needed.into_iter().map(|to| Edge {
            from: id(key),
            to: id(to),
        }));
    }
    Ok(Plan {
        schema: SCHEMA.to_owned(),
        targets: targets.iter().map(|t| (*t).to_owned()).collect(),
        tasks: ordered
            .iter()
            .filter_map(|key| {
                let mut task = tasks.remove(key)?;
                task.workflow_steps = steps.remove(key).into_iter().flatten().collect();
                Some(task)
            })
            .collect(),
        edges,
        builtins: builtins
            .into_iter()
            .map(|(id, steps)| Builtin {
                id,
                workflow_steps: steps.into_iter().collect(),
            })
            .collect(),
        steps: plan_steps,
        affected: None,
    })
}
