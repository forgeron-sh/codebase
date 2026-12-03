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
    pub fn new(mut text: Vec<u8>, limits: &Limits) -> Result<Self, TooLarge> {
        let bytes = u64::try_from(text.len()).unwrap_or(u64::MAX);
        // The offsets are `u32`: the limit is far below, but a larger one cannot be honoured.
        if bytes > limits.max_path_bytes || u32::try_from(text.len()).is_err() {
            return Err(TooLarge::PathBytes {
                bytes,
                limit: limits.max_path_bytes,
            });
        }
        let count = text
            .split(|byte| *byte == 0)
            .filter(|p| !p.is_empty())
            .count();
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        if count > limits.max_entries {
            return Err(TooLarge::Entries {
                count,
                limit: limits.max_entries,
            });
        }
        let mut spans = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
        let mut start = 0_usize;
        for path in text.split(|byte| *byte == 0) {
            if !path.is_empty() {
                // Both fit: the text is shorter than `u32::MAX`.
                let from = u32::try_from(start).unwrap_or(u32::MAX);
                let len = u32::try_from(path.len()).unwrap_or(0);
                spans.push((from, len));
            }
            start = start.saturating_add(path.len()).saturating_add(1);
        }
        let of = |span: &(u32, u32)| slice(&text, *span);
        spans.sort_by(|a, b| of(a).cmp(of(b)));
        spans.dedup_by(|a, b| of(a) == of(b));
        text.shrink_to_fit();
        Ok(Self { text, spans })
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

/// The bytes of `text` a `(start, len)` span names; empty when it is out of range.
pub(crate) fn slice(text: &[u8], (start, len): (u32, u32)) -> &[u8] {
    let start = usize::try_from(start).unwrap_or(usize::MAX);
    let end = start.saturating_add(usize::try_from(len).unwrap_or(0));
    text.get(start..end).unwrap_or_default()
}
