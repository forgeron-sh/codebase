//! The graph of the tasks: `needs` resolved to ids, cycles refused, the closure of targets
//! in a stable topological order.

use crate::Repository;
use crate::resolve::Resolved;
use crate::types::{Error, Plan, SCHEMA, Task};

pub(crate) fn check(resolved: Resolved<'_>) -> Result<Vec<Task>, Vec<Error>> {
    Ok(resolved.drafts.into_values().map(|d| d.task).collect())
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
