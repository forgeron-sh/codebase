//! The task plan (design/06 sections 2 and 3): the resolved task of every project, the graph
//! that targets need, and the refusal of a cycle with its path. No I/O, no process, no clock:
//! nothing is run, hashed or cached here.
//!
//! The input is what `codebase check` already reads: the merged contract (the layers of
//! `extends`, then the repository's own), the texts it was merged from (for the provenance of
//! every field), and the workspace model (projects and project edges).

pub mod codes;
mod graph;
mod reference;
mod resolve;
mod sources;
mod types;

use codebase_model::Workspace;
use codebase_model::contract::Contract;

pub use types::{
    Builtin, Command, CycleStep, Edge, Error, Origin, Plan, SCHEMA, Task, WorkflowStep, json_schema,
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
    graph::plan(repository, resolved, targets)
}
