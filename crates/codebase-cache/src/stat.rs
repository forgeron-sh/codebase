//! The stat cache (MIS-0067, design/06 section 12): the digest of a file, read from a file of
//! the home while the stat of the file is the one it was hashed with.
//!
//! Pure: no process and no clock; the time of "now" is given. The file is one per worktree.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::key::Sum;

/// What the disk says of a file: the fields a digest is kept under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub mtime_ns: i64,
    pub ctime_ns: i64,
    pub inode: u64,
    pub device: u64,
}

/// The digests of the files of one worktree.
#[derive(Clone, Debug, Default)]
pub struct StatCache {
    entries: HashMap<String, (Stamp, i64, Sum)>,
}

impl StatCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn trusted(&self, _path: &str, _stamp: &Stamp) -> Option<Sum> {
        None
    }

    pub fn record(&mut self, _path: &str, _stamp: Stamp, _recorded_ns: i64, _digest: Sum) {}

    pub fn retain(&mut self, _keep: impl Fn(&str) -> bool) {}

    #[must_use]
    pub fn changed(&self) -> bool {
        false
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        Vec::new()
    }

    #[must_use]
    pub fn decode(_bytes: &[u8]) -> Self {
        Self::new()
    }

    #[must_use]
    pub fn load(_file: &Path) -> Self {
        Self::new()
    }

    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(&self, _file: &Path) -> io::Result<()> {
        Ok(())
    }

    #[must_use]
    pub fn file_for(home: &Path, _root: &Path) -> PathBuf {
        home.to_path_buf()
    }
}
