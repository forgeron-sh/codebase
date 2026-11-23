//! The plan (design/04 section 5.2): for every path, who owns it, which of `o`, `w` and `n`
//! exist, and the action when no text merge is needed.

use std::collections::BTreeSet;

use codebase_model::contract::Diagnostic;
use codebase_template::{Lock, Ownership, TemplateError, codes};

use crate::Result;
use crate::render::{Base, Rendering};

/// What to do with a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `w = o = n`.
    Unchanged,
    /// Absent locally and before: new in the target.
    Create,
    /// `w = o`, `n` differs: take `n`.
    Update,
    /// `n = o`, `w` differs: keep `w`.
    Keep,
    /// `w = n`: the same change on both sides.
    Same,
    /// Gone from the target, `w = o`: delete.
    Delete,
    /// All three differ: merge the text (a later mission).
    Merge,
    /// Created on both sides with different content.
    ConflictAdd,
    /// Gone from the target but changed locally.
    ConflictDelete,
    /// Deleted locally but changed in the target.
    ConflictModifyDeleted,
    /// The base was not reproduced: compare `w` and `n` only.
    TwoWay,
}

impl Action {
    /// The name used in the plan.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Create => "create",
            Self::Update => "update",
            Self::Keep => "keep",
            Self::Same => "same",
            Self::Delete => "delete",
            Self::Merge => "merge",
            Self::ConflictAdd => "conflict-add",
            Self::ConflictDelete => "conflict-delete",
            Self::ConflictModifyDeleted => "conflict-modify-deleted",
            Self::TwoWay => "two-way",
        }
    }
}

/// The action for one path, from the three versions (`None` is absent). `base_reproduced` is
/// false when the old render did not match its recorded hash. A `seeded` file is only ever
/// created or kept, whatever else is true of it.
#[must_use]
pub fn classify(
    ownership: Ownership,
    o: Option<&[u8]>,
    w: Option<&[u8]>,
    n: Option<&[u8]>,
    base_reproduced: bool,
) -> Action {
    match ownership {
        Ownership::Seeded => {
            return if o.is_none() && w.is_none() && n.is_some() {
                Action::Create
            } else {
                Action::Keep
            };
        }
        Ownership::Managed | Ownership::Regions | Ownership::Patch => {}
    }
    if !base_reproduced {
        return Action::TwoWay;
    }
    if w == o {
        return if n == o {
            Action::Unchanged
        } else if o.is_none() {
            Action::Create
        } else if n.is_none() {
            Action::Delete
        } else {
            Action::Update
        };
    }
    if n == o {
        return Action::Keep;
    }
    if w == n {
        return Action::Same;
    }
    if o.is_none() {
        Action::ConflictAdd
    } else if n.is_none() {
        Action::ConflictDelete
    } else if w.is_none() {
        Action::ConflictModifyDeleted
    } else {
        Action::Merge
    }
}

/// Reads the working tree, by path relative to the root. `Ok(None)` is a file that is not
/// there. Line endings are not changed.
pub trait WorkingTree {
    /// # Errors
    ///
    /// The file exists and cannot be read; the text says why.
    fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String>;
}

impl<F> WorkingTree for F
where
    F: Fn(&str) -> std::result::Result<Option<Vec<u8>>, String>,
{
    fn read(&self, path: &str) -> std::result::Result<Option<Vec<u8>>, String> {
        self(path)
    }
}

/// What [`plan`] works from.
pub struct PlanInputs<'a> {
    pub old: &'a Base,
    pub new: &'a Rendering,
    pub lock: &'a Lock,
    pub tree: &'a dyn WorkingTree,
    /// The recorded answers that the target no longer asks (from [`crate::new_answers`]).
    pub dropped_answers: Vec<String>,
}

/// A path of the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEntry {
    pub path: String,
    /// From `N`, else from the lock, else from `O`.
    pub ownership: Ownership,
    pub o: bool,
    pub w: bool,
    pub n: bool,
    pub action: Action,
}

/// The plan: entries sorted by path, the `CBK-0412` of the base, the dropped answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub entries: Vec<PlanEntry>,
    pub diagnostics: Vec<Diagnostic>,
    pub dropped_answers: Vec<String>,
}

/// Computes the plan over the union of the paths of `O`, `N` and the lock.
///
/// # Errors
///
/// A file of the working tree cannot be read (`CBK-0401`).
pub fn plan(inputs: &PlanInputs<'_>) -> Result<Plan> {
    let paths: BTreeSet<&str> = inputs
        .old
        .rendering
        .files
        .keys()
        .chain(inputs.new.files.keys())
        .chain(inputs.lock.files.keys())
        .map(String::as_str)
        .collect();
    let mut entries = Vec::new();
    for path in paths {
        let old = inputs.old.rendering.files.get(path);
        let new = inputs.new.files.get(path);
        let working = inputs.tree.read(path).map_err(|message| {
            TemplateError::new(
                codes::UNREADABLE,
                format!("cannot read `{path}` of the working tree: {message}"),
                "an update compares the working tree with both renders",
                "check the permissions of the file, then run the update again",
            )
        })?;
        let ownership = new
            .map(|entry| entry.ownership)
            .or_else(|| inputs.lock.files.get(path).map(|file| file.ownership))
            .or_else(|| old.map(|entry| entry.ownership));
        let (Some(ownership), true) = (
            ownership,
            old.is_some() || new.is_some() || working.is_some(),
        ) else {
            continue;
        };
        let o = old.map(|entry| entry.content.as_slice());
        let n = new.map(|entry| entry.content.as_slice());
        let action = classify(
            ownership,
            o,
            working.as_deref(),
            n,
            !inputs.old.two_way.contains(path),
        );
        entries.push(PlanEntry {
            path: path.to_owned(),
            ownership,
            o: o.is_some(),
            w: working.is_some(),
            n: n.is_some(),
            action,
        });
    }
    Ok(Plan {
        entries,
        diagnostics: inputs.old.diagnostics.clone(),
        dropped_answers: inputs.dropped_answers.clone(),
    })
}
