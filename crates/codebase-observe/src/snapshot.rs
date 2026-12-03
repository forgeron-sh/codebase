//! A snapshot of the listed paths of a repository: the metadata of each, never its content.

use std::collections::VecDeque;
use std::path::Path;

use crate::listing::Listing;
use crate::report::{Change, Kind};

/// How often, in listed paths, a snapshot asks whether the run was interrupted.
pub const INTERRUPT_EVERY: usize = 1_000;

/// The bytes one listed path takes in a snapshot, beside its text.
pub const ENTRY_BYTES: usize = std::mem::size_of::<Entry>();

/// A snapshot was stopped by an interrupt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interrupted;

/// What `symlink_metadata` tells of an entry: on Unix its inode, mode, size, and modification
/// and change times with their nanoseconds; on Windows its attributes (`mode`), size, last
/// write time (`mtime`) and creation time (`ctime`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Fingerprint {
    inode: u64,
    size: u64,
    mtime: i64,
    ctime: i64,
    mode: u32,
    mtime_ns: u32,
    ctime_ns: u32,
}

/// A span of a text of the snapshot: start and length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Span {
    start: u32,
    len: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Listed, and not on the disk.
    Absent,
    UnderLink,
    File(Fingerprint),
    /// The target text is a span of the snapshot's targets.
    Link(Fingerprint, Span),
    Other(Fingerprint),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    path: Span,
    state: State,
}

/// A path that changed between two snapshots, before the outputs are matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Repository-relative, `/`-separated bytes.
    pub path: Vec<u8>,
    pub change: Change,
    pub kind: Kind,
}

/// The state of every listed path at one moment.
#[derive(Debug, Default)]
pub struct Snapshot {
    paths: Vec<u8>,
    targets: Vec<u8>,
    chunks: VecDeque<Vec<Entry>>,
    entries: usize,
    looked_at: u64,
}

impl Snapshot {
    /// The state of each path of `listing` under `root`. `interrupted` is asked every
    /// [`INTERRUPT_EVERY`] paths.
    ///
    /// # Errors
    ///
    /// `interrupted` said so.
    pub fn take(
        root: &Path,
        listing: Listing,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<Self, Interrupted> {
        let _ = (root, interrupted);
        Ok(Self {
            paths: listing.text,
            ..Self::default()
        })
    }

    /// The snapshot of `listing` that follows this one, and what changed between the two. This
    /// one is consumed as the next is taken.
    ///
    /// # Errors
    ///
    /// `interrupted` said so.
    pub fn advance(
        self,
        root: &Path,
        listing: Listing,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<(Self, Vec<Written>), Interrupted> {
        let next = Self::take(root, listing, interrupted)?;
        Ok((next, Vec::new()))
    }

    /// The number of listed paths.
    #[must_use]
    pub fn entries(&self) -> usize {
        self.entries
    }

    /// The bytes of path text.
    #[must_use]
    pub fn path_bytes(&self) -> usize {
        self.paths.len()
    }

    /// The number of `symlink_metadata` and `read_link` calls the snapshot made.
    #[must_use]
    pub fn looked_at(&self) -> u64 {
        self.looked_at
    }

    /// The bytes the snapshot holds: its entries, its texts and its chunks, by their capacity.
    #[must_use]
    pub fn approx_bytes(&self) -> usize {
        0
    }

    /// What the snapshot recorded of `path`: `None` when it is not listed or absent.
    #[must_use]
    pub fn kind(&self, path: &str) -> Option<Kind> {
        let _ = path;
        None
    }
}

/// What changed from `before` to `after`, sorted by path.
#[must_use]
pub fn diff(before: &Snapshot, after: &Snapshot) -> Vec<Written> {
    let _ = (before, after);
    Vec::new()
}
