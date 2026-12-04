//! The inputs and the plan of an update (design/04 sections 5, 6 and 7, MIS-0009).
//!
//! An update starts from three trees and writes nothing: `O`, what the locked layers render
//! with the recorded answers, checked against the hashes recorded when the repository was made
//! ([`render_old`]); `N`, what the target layers render with the new answers ([`new_answers`],
//! [`render_new`]); and `W`, the working tree, read through a [`WorkingTree`]. [`plan`] says
//! for every path what to do when no text merge is needed ([`Action`]).
//!
//! The crate does no I/O of its own. Fetching layers, reading the disk and talking to git
//! belong to `codebase-vcs` and to the binary. Everything here is a pure function of its
//! inputs: sorted maps, no clock, no environment, so the same inputs give the same plan on
//! every system.

mod answers;
mod changelog;
mod check;
mod diff;
mod guide;
mod merge;
mod migrate;
mod outcome;
mod ownership;
mod plan;
mod record;
mod regions;
mod render;
mod state;
mod target;
mod version;

pub use answers::{NewAnswers, new_answers};
pub use changelog::changelog_excerpt;
pub use check::{
    CHECK_SCHEMA, CheckReport, EXIT_BEHIND, EXIT_BREAKING, EXIT_CURRENT, LayerStatus, UpdateKind,
    json_schema as check_update_schema, update_kind,
};
pub use codebase_template::{KeyConflict, Result, TemplateError};
pub use diff::unified_diff;
pub use guide::{GUIDE_HEADER, guide};
pub use merge::{
    ConflictStyle, FileMerge, LineRange, MergeOptions, Merged, diff3_merge, three_way,
};
pub use migrate::{
    Executed, Files, LayerChange, Selected, Tree, run as run_migrations,
    select as select_migrations,
};
pub use outcome::{Conflict, ConflictKind, Content, Outcome, OutcomeKind, Reason, Side, Sides};
pub use ownership::{
    FileInputs, MergeInputs, TwoWay, UpdateOptions, merge_file, merge_update, merge_update_labelled,
};
pub use plan::{Action, Plan, PlanEntry, PlanInputs, WorkingTree, classify, plan};
pub use record::{Bookkeeping, bookkeeping, kept_tables};
pub use render::{Base, Entry, Rendering, render_new, render_old, render_old_moved};
pub use state::{
    Blob, ConflictState, FindingState, KeyValues, LayerState, Marker, MarkerKind, Markers,
    MigrationState, PathState, Pending, ReferenceState, STATE_DIR, STATE_FILE, STATE_SCHEMA,
    STATUS_SCHEMA, Span, State, Status, StatusConflict, StatusKept, StatusLayer, Versions, codes,
    content_hash, find_markers, marker_blocks, state_schema, status_schema,
};
pub use target::{Request, check_target, parse_request, target_reference};
pub use version::{is_release_tag, latest_tag};
