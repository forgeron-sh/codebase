//! What the task key reads from the repository (MIS-0054, DEC-0060): the files git lists, read
//! once each (`tree`), and the components of a task made from them (`gather`). The encoding and
//! the digests are in `codebase-cache`; nothing here is stored or written.

pub(crate) mod gather;
pub(crate) mod tree;

#[cfg(test)]
mod key_vs_affected;
