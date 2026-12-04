//! The task plan (design/06 sections 2 and 3): the resolved task of every project, the graph
//! that targets need, and the refusal of a cycle with its path. No I/O, no process, no clock:
//! nothing is run, hashed or cached here. With `--affected`, [`plan_affected`] keeps the tasks
//! a change can reach, from the repository at the merge base and the changed paths that the
//! binary reads with `git` (MIS-0039).
//!
//! The input is what `codebase check` already reads: the merged contract (the layers of
//! `extends`, then the repository's own), the texts it was merged from (for the provenance of
//! every field), and the workspace model (projects and project edges).

mod affected;
pub mod codes;
mod graph;
mod reference;
mod resolve;
mod sources;
mod types;

use codebase_model::Workspace;
use codebase_model::contract::{Contract, workflow_problems};

pub use affected::{Analysis, Base, Change, analyse, plan_affected};
pub use types::{
    Affected, Builtin, Command, CycleStep, Edge, Error, Origin, Plan, PlanStep, Reason, ReasonKind,
    SCHEMA, Task, WorkflowStep, json_schema,
};

/// One text the contract was merged from.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The layer, as `extends` names it; `None` for the repository's own contract.
    pub layer: Option<&'a str>,
    /// `codebase.toml`, or the path of the fragment inside its layer.
    pub file: &'a str,
    pub text: &'a str,
}

/// What the plan is computed from.
#[derive(Clone, Copy, Debug)]
pub struct Repository<'a> {
    /// The merged contract.
    pub contract: &'a Contract,
    /// The texts of the merge, in the order of the merge: the fragments of the layers, then
    /// the repository's own contract last.
    pub sources: &'a [Source<'a>],
    pub workspace: &'a Workspace,
}

/// The resolved task of every project, sorted by project then name, each with its `needs`
/// resolved to task ids.
///
/// # Errors
///
/// Every problem found, collected: a selector or a `needs` entry that cannot be read or that
/// points nowhere, an override that names no project, a task without a command, a cycle.
pub fn resolve(repository: &Repository<'_>) -> Result<Vec<Task>, Vec<Error>> {
    let resolved = resolve::tasks(repository);
    graph::check(repository, resolved)
}

/// The plan of `targets`: `name`, `project#name` or `selector#name`.
///
/// # Errors
///
/// As for [`resolve`], and a target that cannot be read or selects nothing; every problem is
/// reported, not only the first.
pub fn plan(repository: &Repository<'_>, targets: &[&str]) -> Result<Plan, Vec<Error>> {
    let resolved = resolve::tasks(repository);
    graph::plan(repository, resolved, targets, None)
}

/// The problems of the workflows of the merged contract `contract` (CBK-0539), each with the
/// text and line of its workflow or step among `sources` (the texts of the merge, in its
/// order): a workflow of a layer named like a task of the repository, or the reverse, though
/// each text is valid alone. The same errors that [`plan`] refuses; `codebase check` reports
/// them once the layers are merged. Empty for a contract with no such problem, whose `sources`
/// are then not read.
#[must_use]
pub fn workflow_errors(contract: &Contract, sources: &[Source<'_>]) -> Vec<Error> {
    let problems = workflow_problems(contract);
    if problems.is_empty() {
        return Vec::new();
    }
    graph::workflow_errors(contract, problems, &sources::Sources::new(sources))
}
