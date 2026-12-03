//! The graph of the tasks: `needs` resolved to ids, cycles refused, the closure of targets
//! in a stable topological order.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use codebase_model::Workspace;
use codebase_model::contract::{
    BUILTIN_PREFIX, BUILTINS, Contract, Step, WorkflowProblem, codes as contract_codes,
    workflow_problems,
};

use crate::Repository;
use crate::codes;
use crate::reference::{Parsed, Selected, names as project_names, parse, select};
use crate::resolve::Resolved;
use crate::sources::Sources;
use crate::types::{Builtin, CycleStep, Edge, Error, Origin, Plan, SCHEMA, Task, WorkflowStep};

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
    (graph, errors)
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
            Error::new(
                contract_codes::WORKFLOW,
                problem.what,
                problem.why,
                problem.fix,
                origin,
            )
        })
        .collect()
}

/// What the targets select: the tasks, each with the workflow steps that select it, and the
/// built-in steps.
#[derive(Default)]
struct Selection {
    roots: BTreeSet<Key>,
    steps: BTreeMap<Key, BTreeSet<WorkflowStep>>,
    builtins: BTreeMap<String, BTreeSet<WorkflowStep>>,
}

/// Adds what the target `text` selects: a workflow's steps, or the tasks of a target.
fn select_target(
    repository: &Repository<'_>,
    resolved: &Resolved<'_>,
    projects: &Projects<'_>,
    text: &str,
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
    // The lines of the steps, found once, at the first step that fails.
    let mut lines: Option<Vec<Option<Origin>>> = None;
    for (index, raw) in workflow.steps.iter().enumerate() {
        let at = WorkflowStep {
            workflow: text.to_owned(),
            position: u32::try_from(index + 1).unwrap_or(u32::MAX),
            step: raw.clone(),
        };
        match Step::of(raw) {
            Step::Builtin(name) => {
                // A built-in that is not one is a problem of the contract, reported already.
                if BUILTINS.contains(&name) {
                    selection
                        .builtins
                        .entry(format!("{BUILTIN_PREFIX}{name}"))
                        .or_default()
                        .insert(at);
                }
            }
            // A step that names a workflow is a problem of the contract, reported already.
            Step::Target(step) if repository.contract.workflows.contains_key(step) => {}
            Step::Target(step) => match target(resolved, projects, step) {
                Ok(found) => {
                    for key in found {
                        selection
                            .steps
                            .entry(key.clone())
                            .or_default()
                            .insert(at.clone());
                        selection.roots.insert(key);
                    }
                }
                Err(mut error) => {
                    error.what = format!(
                        "workflow `{text}`, step {} (`{step}`): {}",
                        at.position, error.what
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
    resolved: Resolved<'_>,
    targets: &[&str],
    keep: Option<&Keep<'_>>,
) -> Result<Plan, Vec<Error>> {
    let projects = Projects::new(repository.workspace);
    let (graph, mut errors) = checked(&projects, &resolved);
    errors.extend(workflow_errors(
        repository.contract,
        workflow_problems(repository.contract),
        &resolved.sources,
    ));
    let mut selection = Selection::default();
    for text in targets {
        select_target(
            repository,
            &resolved,
            &projects,
            text,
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
    } = selection;
    if let Some(keep) = keep {
        roots.retain(|key| keep.affected.contains(&id(key)));
        if !keep.builtins {
            builtins.clear();
        }
    }
    let nodes = closure(&graph, roots);
    let ordered = order(&graph, &nodes);
    let position: BTreeMap<&Key, usize> = ordered.iter().enumerate().map(|(i, k)| (k, i)).collect();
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
        affected: None,
    })
}
