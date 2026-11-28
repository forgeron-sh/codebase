//! The resolved task of every project: `for` selectors, project overrides, provenance.

use std::collections::BTreeMap;

use crate::Repository;
use crate::sources::{Scope, Sources};
use crate::types::{Error, Task};

/// A task resolved but for its `needs`, which are still as written.
pub(crate) struct Draft {
    pub(crate) task: Task,
    pub(crate) needs: Vec<String>,
    /// The table the `needs` entries are written in.
    pub(crate) needs_scope: Scope,
}

/// Every task of every project, keyed by project then name, and the problems found.
pub(crate) struct Resolved<'a> {
    pub(crate) drafts: BTreeMap<(String, String), Draft>,
    pub(crate) errors: Vec<Error>,
    pub(crate) sources: Sources<'a>,
}

pub(crate) fn tasks<'a>(repository: &Repository<'a>) -> Resolved<'a> {
    Resolved {
        drafts: BTreeMap::new(),
        errors: Vec::new(),
        sources: Sources::new(repository.sources),
    }
}
