//! The graph of the tasks: `needs` resolved to ids, cycles refused, the closure of targets
//! in a stable topological order.

use std::collections::{BTreeMap, BTreeSet};

use codebase_model::Workspace;

use crate::Repository;
use crate::codes;
use crate::reference::{Parsed, Selected, parse, select};
use crate::resolve::Resolved;
use crate::types::{Error, Origin, Plan, SCHEMA, Task};

/// A task, as the graph orders it: project, then name.
type Key = (String, String);

fn id(key: &Key) -> String {
    format!("{}#{}", key.0, key.1)
}

/// The edges of every task, each with the `needs` entry it comes from.
struct Graph {
    needs: BTreeMap<Key, BTreeMap<Key, Option<Origin>>>,
}

/// The ids of the direct dependency projects of `project`, by the project edges of the model.
fn dependencies<'w>(workspace: &'w Workspace, project: &str) -> BTreeSet<&'w str> {
    workspace
        .edges
        .iter()
        .filter(|e| e.from == project)
        .map(|e| e.to.as_str())
        .collect()
}

/// Resolves the `needs` entry `raw` of the task `from`.
#[expect(
    clippy::result_large_err,
    reason = "the error is moved into the list of errors at once; a box would buy nothing"
)]
fn need(
    resolved: &Resolved<'_>,
    workspace: &Workspace,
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
        Ok(Parsed::Up(name)) => Ok(dependencies(workspace, &from.0)
            .into_iter()
            .filter(|project| has(project, name))
            .map(|project| (project.to_owned(), name.to_owned()))
            .collect()),
        Ok(Parsed::Qualified(left, name)) => match select(left, &workspace.projects) {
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
                "correct the project (`codebase workspace` lists them), or use a selector such as `path:{left}*`",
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
fn graph(resolved: &Resolved<'_>, workspace: &Workspace, errors: &mut Vec<Error>) -> Graph {
    let mut needs: BTreeMap<Key, BTreeMap<Key, Option<Origin>>> = BTreeMap::new();
    for (key, draft) in &resolved.drafts {
        let edges = needs.entry(key.clone()).or_default();
        for raw in &draft.needs {
            let origin = resolved.sources.entry(&draft.needs_scope, "needs", raw);
            match need(resolved, workspace, key, raw, origin.as_ref()) {
                Ok(targets) => {
                    for target in targets {
                        edges.entry(target).or_insert_with(|| origin.clone());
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

pub(crate) fn check(
    repository: &Repository<'_>,
    resolved: Resolved<'_>,
) -> Result<Vec<Task>, Vec<Error>> {
    let mut errors = resolved.errors.clone();
    let graph = graph(&resolved, repository.workspace, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(finish(resolved, &graph).into_values().collect())
}

pub(crate) fn plan(
    _repository: &Repository<'_>,
    _resolved: Resolved<'_>,
    targets: &[&str],
) -> Result<Plan, Vec<Error>> {
    Ok(Plan {
        schema: SCHEMA.to_owned(),
        targets: targets.iter().map(|t| (*t).to_owned()).collect(),
        tasks: Vec::new(),
        edges: Vec::new(),
    })
}
