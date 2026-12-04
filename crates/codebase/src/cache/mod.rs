//! What the task key reads from the repository (MIS-0054, DEC-0060): the files git lists, read
//! once each (`tree`), and the components of a task made from them (`gather`). The encoding and
//! the digests are in `codebase-cache`.
//!
//! And, with the local cache (MIS-0055, DEC-0063), what a task leaves in the repository: the
//! paths its output globs cover (`outputs`), their capture into a record of the store
//! (`capture`) and their restore from one (`restore`). The run that uses them is `run::cache`.

pub(crate) mod capture;
pub(crate) mod command;
pub(crate) mod gather;
pub(crate) mod outputs;
pub(crate) mod restore;
pub(crate) mod tree;
pub(crate) mod verify;

#[cfg(test)]
mod key_vs_affected;
