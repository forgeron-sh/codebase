//! The stat cache (MIS-0067, design/06 section 12): the digest of a file, read from a file of
//! the home while the stat of the file is the one it was hashed with, the technique of git's
//! index. It only skips work: a digest it gives is the digest a read would give, or it gives
//! none.
//!
//! Pure: no process, no clock (the time of "now" is given), and no file but the one it is given.
//! One file for each worktree, `meta/stat/<sha256 of the root>` under the home; its format is
//! written by hand:
//!
//! ```text
//! "CBSTAT\0\0"  version u32  count u64
//! count x ( path_len u32, path, size u64, mtime_ns i64, ctime_ns i64, inode u64, device u64,
//!           recorded_ns i64, digest 32 bytes )
//! sha256 of everything above (32 bytes)
//! ```
//!
//! Integers are little endian. A file that is empty, cut, longer than it says, of another
//! version or whose checksum is wrong is an empty cache, never an error. It is written under a
//! temporary name and renamed, so a reader sees a whole file or none.
//!
//! An entry is **trusted** only when the stat of the file equals it on every field, and the
//! file was stable for [`STABLE_NS`] before it was hashed (`max(mtime, ctime) + 2 s <=
//! recorded`), the "racy clean" rule of git: a file written twice within one tick of the clock
//! has two contents and one stat, so a file modified close to the time it was hashed is hashed
//! again until it is older. A time in the future is never stable.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::key::Sum;

/// How long a file must have been left alone, before the moment it was hashed, for its digest
/// to be trusted afterwards: 2 s, in nanoseconds.
pub const STABLE_NS: i64 = 2_000_000_000;

/// The first bytes of the file.
const MAGIC: &[u8; 8] = b"CBSTAT\0\0";

/// The version of the format.
const VERSION: u32 = 1;

/// The bytes of an entry, without its path.
const FIXED: usize = 8 + 8 + 8 + 8 + 8 + 8 + 32;

/// What the disk says of a file: the fields a digest is kept under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub mtime_ns: i64,
    pub ctime_ns: i64,
    pub inode: u64,
    pub device: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    stamp: Stamp,
    /// When the file was hashed, nanoseconds since the epoch.
    recorded_ns: i64,
    digest: Sum,
}

/// The digests of the files of one worktree.
#[derive(Clone, Debug, Default)]
pub struct StatCache {
    entries: HashMap<String, Entry>,
    changed: bool,
}

impl StatCache {
    /// An empty cache.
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

    /// The digest recorded for `path`, when `stamp` is the stat it was recorded with and the
    /// file was stable when it was hashed.
    #[must_use]
    pub fn trusted(&self, path: &str, stamp: &Stamp) -> Option<Sum> {
        let entry = self.entries.get(path)?;
        if entry.stamp != *stamp {
            return None;
        }
        let latest = stamp.mtime_ns.max(stamp.ctime_ns);
        (latest.checked_add(STABLE_NS)? <= entry.recorded_ns).then_some(entry.digest)
    }

    /// Records that `path`, with `stamp`, had `digest` when it was hashed at `recorded_ns`
    /// (read the clock before the file is looked at).
    pub fn record(&mut self, path: &str, stamp: Stamp, recorded_ns: i64, digest: Sum) {
        let entry = Entry {
            stamp,
            recorded_ns,
            digest,
        };
        if self.entries.get(path) != Some(&entry) {
            self.entries.insert(path.to_owned(), entry);
            self.changed = true;
        }
    }

    /// Drops the entries whose path `keep` does not accept.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        let before = self.entries.len();
        self.entries.retain(|path, _| keep(path));
        if self.entries.len() != before {
            self.changed = true;
        }
    }

    /// Whether something was recorded or dropped since it was made or loaded.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// The bytes of the file, entries sorted by path so that equal caches give equal bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut paths: Vec<&String> = self.entries.keys().collect();
        paths.sort();
        let mut out = Vec::with_capacity(8 + 4 + 8 + 32 + self.entries.len() * (FIXED + 40));
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&u64::try_from(self.entries.len()).unwrap_or(0).to_le_bytes());
        for path in paths {
            let Some(entry) = self.entries.get(path) else {
                continue;
            };
            out.extend_from_slice(&u32::try_from(path.len()).unwrap_or(0).to_le_bytes());
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(&entry.stamp.size.to_le_bytes());
            out.extend_from_slice(&entry.stamp.mtime_ns.to_le_bytes());
            out.extend_from_slice(&entry.stamp.ctime_ns.to_le_bytes());
            out.extend_from_slice(&entry.stamp.inode.to_le_bytes());
            out.extend_from_slice(&entry.stamp.device.to_le_bytes());
            out.extend_from_slice(&entry.recorded_ns.to_le_bytes());
            out.extend_from_slice(&entry.digest.0);
        }
        let sum = Sum::of(&out);
        out.extend_from_slice(&sum.0);
        out
    }

    /// The cache `bytes` hold; an empty one when they are not a file of this version, whole.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Self {
        Self::parse(bytes).unwrap_or_default()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let body_len = bytes.len().checked_sub(32)?;
        let (body, tail) = bytes.split_at_checked(body_len)?;
        if Sum::of(body).0.as_slice() != tail {
            return None;
        }
        let mut reader = Reader(body);
        if reader.take(8)? != MAGIC.as_slice() || reader.u32()? != VERSION {
            return None;
        }
        let count = reader.u64()?;
        let mut entries = HashMap::new();
        for _ in 0..count {
            let length = usize::try_from(reader.u32()?).ok()?;
            let path = String::from_utf8(reader.take(length)?.to_vec()).ok()?;
            let stamp = Stamp {
                size: reader.u64()?,
                mtime_ns: reader.i64()?,
                ctime_ns: reader.i64()?,
                inode: reader.u64()?,
                device: reader.u64()?,
            };
            let recorded_ns = reader.i64()?;
            let digest = Sum(reader.take(32)?.try_into().ok()?);
            entries.insert(
                path,
                Entry {
                    stamp,
                    recorded_ns,
                    digest,
                },
            );
        }
        reader.0.is_empty().then_some(Self {
            entries,
            changed: false,
        })
    }

    /// The cache the file holds; an empty one when it is missing or not readable.
    #[must_use]
    pub fn load(file: &Path) -> Self {
        fs::read(file)
            .map(|bytes| Self::decode(&bytes))
            .unwrap_or_default()
    }

    /// Writes the file under a temporary name beside it, then renames it.
    ///
    /// # Errors
    ///
    /// The directory or the file cannot be made or written.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let parent = file.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let name = file
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let temporary = parent.join(format!(
            "{name}.tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = fs::File::create(&temporary).and_then(|mut handle| {
            handle.write_all(&self.encode())?;
            handle.flush()
        });
        if let Err(error) = written {
            fs::remove_file(&temporary).ok();
            return Err(error);
        }
        fs::rename(&temporary, file).inspect_err(|_| {
            fs::remove_file(&temporary).ok();
        })
    }

    /// The file of the worktree at `root`: `meta/stat/<sha256 of the root>` under `home`.
    #[must_use]
    pub fn file_for(home: &Path, root: &Path) -> PathBuf {
        home.join("meta")
            .join("stat")
            .join(Sum::of(root.to_string_lossy().as_bytes()).hex())
    }
}

/// A cursor over bytes that never indexes.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}
