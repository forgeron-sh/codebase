//! The collection of the store (MIS-0056, DEC-0061 6): least recently used records first, then
//! a mark and sweep of the blobs, under the exclusive lock.

use std::time::{Duration, SystemTime};

use super::{Lock, Problem, Store};

/// What the store holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub records: u64,
    pub blobs: u64,
    /// The bytes of the records and of the blobs.
    pub bytes: u64,
}

/// What a collection removed, and what is left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collected {
    pub records: u64,
    pub blobs: u64,
    pub bytes: u64,
    /// `last/` entries whose record is gone or unreadable.
    pub last: u64,
    /// Counters of runs older than 90 days.
    pub stats: u64,
    /// Temporary names older than one hour.
    pub temporary: u64,
    /// What could not be removed (a directory the owner cannot write).
    pub failed: u64,
    pub after: Usage,
}

impl Store {
    /// The store lock, exclusive, waiting up to `wait`.
    ///
    /// # Errors
    ///
    /// [`super::codes::BUSY`] after `wait`; the lock file cannot be made or opened.
    pub fn lock_exclusive(&self, _wait: Duration) -> Result<Lock, Problem> {
        Err(Problem::unusable("not built"))
    }

    /// The store lock, exclusive, when it is free now; `None` when a run or a collection holds it.
    ///
    /// # Errors
    ///
    /// The lock file cannot be made or opened.
    pub fn try_lock_exclusive(&self) -> Result<Option<Lock>, Problem> {
        Err(Problem::unusable("not built"))
    }

    /// What the store holds, read without a lock.
    ///
    /// # Errors
    ///
    /// A directory of the store cannot be read, or is a link.
    pub fn usage(&self) -> Result<Usage, Problem> {
        Err(Problem::unusable("not built"))
    }

    /// Removes records, least recently used first, until what the kept ones reach fits in
    /// `max_bytes`, then every blob no kept record reaches, the `last/` entries without a record,
    /// the counters older than 90 days and the temporary names older than an hour. `lock` must be
    /// the exclusive lock.
    ///
    /// # Errors
    ///
    /// `lock` is not exclusive, or the store cannot be read.
    pub fn gc(
        &self,
        _lock: &Lock,
        _max_bytes: u64,
        _now: SystemTime,
    ) -> Result<Collected, Problem> {
        Err(Problem::unusable("not built"))
    }
}
