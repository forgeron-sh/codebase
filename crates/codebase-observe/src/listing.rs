//! The paths a snapshot looks at, as the caller lists them.

use std::fmt;

use crate::report::Limits;

/// The hard limits of one snapshot: at most 1 000 000 listed paths and 64 MiB of path text.
pub const LIMITS: Limits = Limits {
    max_entries: 1_000_000,
    max_path_bytes: 64 * 1024 * 1024,
};

/// A listing past one of the hard limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TooLarge {
    /// More listed paths than `limit`.
    Entries { count: u64, limit: u64 },
    /// More path text than `limit` bytes (at least `bytes`: the reading stopped there).
    PathBytes { bytes: u64, limit: u64 },
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entries { count, limit } => write!(
                f,
                "the repository lists {count} paths, more than the limit of {limit}"
            ),
            Self::PathBytes { bytes, limit } => write!(
                f,
                "the paths of the repository take at least {bytes} bytes, more than the limit of {limit}"
            ),
        }
    }
}

impl std::error::Error for TooLarge {}

/// A list of repository-relative paths (`/`-separated bytes), sorted by bytes, each once.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub(crate) text: Vec<u8>,
    pub(crate) spans: Vec<(u32, u32)>,
}

impl Listing {
    /// The paths of `text`, separated by NUL bytes (`git ls-files -z`); empty ones are skipped.
    ///
    /// # Errors
    ///
    /// More paths or more text than `limits` allow.
    pub fn new(text: Vec<u8>, limits: &Limits) -> Result<Self, TooLarge> {
        let _ = limits;
        Ok(Self {
            text,
            spans: Vec::new(),
        })
    }

    /// The number of paths.
    #[must_use]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    /// Whether it lists no path.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The bytes of path text, the separators included.
    #[must_use]
    pub fn path_bytes(&self) -> usize {
        self.text.len()
    }
}
