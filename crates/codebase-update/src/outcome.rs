//! What the merge says about each path (design/04 section 5.3): the new content, one outcome,
//! the reason and, for a conflict, its kind and where it is.

use codebase_model::contract::Diagnostic;
use codebase_template::{KeyConflict, Ownership};

use crate::merge::LineRange;

/// What happened to a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeKind {
    /// A file that did not exist is written.
    Created,
    /// The file takes the new version, it had no local change.
    Updated,
    /// Local and upstream changes are both in the file, no conflict.
    Merged,
    /// Something needs a decision; see [`Conflict`].
    Conflict,
    /// The file stays as it is, although the new version differs or is gone.
    Kept,
    /// The file is removed.
    Deleted,
    /// Nothing to do: the file already is what the new version says.
    Unchanged,
}

impl OutcomeKind {
    /// The name used in the report.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Merged => "merged",
            Self::Conflict => "conflict",
            Self::Kept => "kept",
            Self::Deleted => "deleted",
            Self::Unchanged => "unchanged",
        }
    }
}

/// Why a path got its outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// New in the target layers.
    NewUpstream,
    /// The file is `seeded`: created once, then the user's.
    Seeded,
    /// The working tree had no change to protect.
    NoLocalChanges,
    /// The new version equals the old one: nothing came from upstream.
    UpstreamUnchanged,
    /// Both sides made the same change.
    SameChange,
    /// The three versions are equal.
    UpToDate,
    /// Local and upstream changes were merged.
    LocalAndUpstream,
    /// The user deleted the file and upstream did not change it: it stays deleted.
    DeletedLocally,
    /// No layer generates the file, it is the user's.
    NotGenerated,
    /// The base was not reproduced: the file was compared with its recorded hash.
    TwoWay,
    /// See the conflict.
    Conflict,
    /// Upstream changed only tables kept as the owner's: the file stays as it is, and
    /// `kept_keys` names them (MIS-0047).
    KeptTables,
}

impl Reason {
    /// The name used in the report.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewUpstream => "new-upstream",
            Self::Seeded => "seeded",
            Self::NoLocalChanges => "no-local-changes",
            Self::UpstreamUnchanged => "upstream-unchanged",
            Self::SameChange => "same-change",
            Self::UpToDate => "up-to-date",
            Self::LocalAndUpstream => "local-and-upstream",
            Self::DeletedLocally => "deleted-locally",
            Self::NotGenerated => "not-generated",
            Self::TwoWay => "two-way",
            Self::Conflict => "conflict",
            Self::KeptTables => "kept-tables",
        }
    }
}

/// What the caller does with the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// The file stays as it is (or stays absent).
    Leave,
    /// The file gets these bytes.
    Write(Vec<u8>),
    /// The file is removed.
    Remove,
}

/// The kind of a conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// Both sides changed the same lines.
    Lines,
    /// Both sides changed the same key of a patched file.
    Keys,
    /// Both sides changed a file that is not text.
    Binary,
    /// Both sides created the file, with different content.
    Add,
    /// Edited locally, deleted upstream.
    DeletedUpstream,
    /// Deleted locally, changed upstream.
    DeletedLocally,
    /// The base was not reproduced and the file differs from its recorded hash.
    NoBase,
    /// A layer changed the ownership of the file.
    OwnershipChanged,
    /// A region gone upstream was edited locally.
    RegionDeleted,
    /// A region of the layers has no markers in the working tree.
    RegionMissing,
    /// A file cannot be read as the format its patch needs.
    Unreadable,
}

impl ConflictKind {
    /// The name used in the report.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lines => "lines",
            Self::Keys => "keys",
            Self::Binary => "binary",
            Self::Add => "add",
            Self::DeletedUpstream => "deleted-upstream",
            Self::DeletedLocally => "deleted-locally",
            Self::NoBase => "no-base",
            Self::OwnershipChanged => "ownership-changed",
            Self::RegionDeleted => "region-deleted",
            Self::RegionMissing => "region-missing",
            Self::Unreadable => "unreadable",
        }
    }
}

/// The side a style of conflict took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The working tree's.
    Ours,
    /// The new version's.
    Theirs,
}

/// The two versions of a file that conflict; `None` is a file that does not exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sides {
    /// The working tree's.
    pub yours: Option<Vec<u8>>,
    /// The new version's.
    pub theirs: Option<Vec<u8>>,
}

/// A conflict and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub kind: ConflictKind,
    /// The lines of the new content, one range per conflict in the text.
    pub lines: Vec<LineRange>,
    /// The keys changed on both sides.
    pub keys: Vec<KeyConflict>,
    /// The regions concerned, by id.
    pub regions: Vec<String>,
    /// Set when the style `ours` or `theirs` already took a side for every conflict.
    pub resolved: Option<Side>,
    /// Both versions, for the conflicts of a whole file.
    pub sides: Option<Sides>,
    /// With the style `rej`: the upstream hunks that did not apply, as a unified diff.
    pub rejected: Option<String>,
}

/// The outcome of one path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub path: String,
    pub ownership: Ownership,
    pub kind: OutcomeKind,
    pub reason: Reason,
    pub content: Content,
    pub conflict: Option<Conflict>,
    /// Keys that no layer patches any more and that were edited locally, and tables the owner
    /// wrote under a patched key that the layers would write otherwise: they stay.
    pub kept_keys: Vec<String>,
    /// The tables of the file that are the owner's after the update (MIS-0047), to record in
    /// `.codebase/answers.toml`; `None` when the keys of the file were not merged, so that what
    /// is recorded for it stays.
    pub owned_tables: Option<Vec<String>>,
    /// `CBK-0412` when the base of the file was not reproduced.
    pub diagnostics: Vec<Diagnostic>,
}
