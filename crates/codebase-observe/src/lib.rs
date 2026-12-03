//! Observe mode of `codebase run` (`design/07` section 3, MIS-0042): the write-diff half. A
//! [`Snapshot`] of the repository is taken before and after each task, from a [`Listing`] of
//! repository-relative paths the caller gives (git's tracked files and its untracked files that
//! are not ignored); the [diff](Snapshot::advance) of the two is every path the task created,
//! modified or removed, and the [`report`](task_report) keeps those outside its declared
//! [`Outputs`].
//!
//! A snapshot reads metadata only, with `symlink_metadata`: it never follows a link, never opens
//! a file, never reads a content. It runs no process, calls no git, starts no thread. The binary
//! (`crates/codebase/src/run/`) is its only caller (`deny.toml`).

mod listing;
mod outputs;
mod report;
mod snapshot;

pub use listing::{LIMITS, Listing, TooLarge};
pub use outputs::Outputs;
pub use report::{
    Change, Excluded, Kind, Limits, MAX_TEXT_PATHS, MAX_WRITES, Report, SCHEMA, Stats, Status,
    TaskReport, Write, escape_path, json_schema, task_report,
};
pub use snapshot::{ENTRY_BYTES, INTERRUPT_EVERY, Interrupted, Snapshot, Written, diff};
