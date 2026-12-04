//! The collection of the store (MIS-0056, DEC-0061 6): least recently used records first, then
//! a mark and sweep of the blobs, under the exclusive lock.
//!
//! The order is what makes a crash harmless: the records that go are removed first, so that no
//! record ever names a blob that is gone; the blobs no kept record reaches follow. A process
//! killed in between leaves orphan blobs, which the next collection removes.
//!
//! Nothing is read or removed through a link: a directory of the store that is a link is
//! refused, an entry that is a link is never followed (it is removed as a name, or left), and
//! only names made of 64 hexadecimal digits are the store's blobs and records. Nothing outside
//! the store's own directories is touched, and `releases/` and `.locks/` are never listed.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use prost::Message;

use super::{
    Lock, MAX_RECORD, Problem, Stage, Store, blobs_named, is_hex_digest, make_writable, preimage_of,
};
use crate::key::Sum;
use crate::record::ActionResult;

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
    /// The bytes of the records and of the blobs removed.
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

/// The counters of a run are kept this long.
const STATS_AGE: Duration = Duration::from_secs(90 * 86_400);

/// A temporary name is taken for the one of a process that died after this long.
const TMP_AGE: Duration = Duration::from_secs(3600);

/// A file of `cas/` or `ac/` named by 64 hexadecimal digits.
struct Item {
    path: PathBuf,
    hash: String,
    len: u64,
    modified: SystemTime,
}

/// A record read for the collection.
struct Seen {
    item: Item,
    /// The blobs it reaches, with their sizes; `None` when it cannot be used.
    blobs: Option<Vec<(String, u64)>>,
}

impl Store {
    /// `Ok(true)` when `path` is a directory that is not a link, `Ok(false)` when it is not
    /// there.
    fn real_dir(path: &Path) -> Result<bool, Problem> {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_dir() => Ok(true),
            Ok(_) => Err(Problem::unusable(format!(
                "`{}` is a link or a file where the store expects a directory: nothing was read or removed through it",
                path.display()
            ))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(Problem::unusable(format!(
                "`{}` cannot be read: {error}",
                path.display()
            ))),
        }
    }

    /// The entries of a directory that is not a link, with their kind (a link is not followed).
    fn entries(dir: &Path) -> Result<Vec<(PathBuf, String, fs::FileType)>, Problem> {
        if !Self::real_dir(dir)? {
            return Ok(Vec::new());
        }
        let read = fs::read_dir(dir).map_err(|error| {
            Problem::unusable(format!("`{}` cannot be read: {error}", dir.display()))
        })?;
        let mut out = Vec::new();
        for entry in read {
            let entry = entry.map_err(|error| {
                Problem::unusable(format!("`{}` cannot be read: {error}", dir.display()))
            })?;
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            out.push((entry.path(), name, kind));
        }
        out.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(out)
    }

    /// The files of `cas/sha256/<2>/` or `ac/sha256/<2>/` named by a digest: regular files in
    /// real directories. Links, strange names and other directories are left out. The names
    /// that are links (named by a digest) are returned apart, to be removed as names.
    fn items(&self, top: &str) -> Result<(Vec<Item>, Vec<PathBuf>), Problem> {
        let mut items = Vec::new();
        let mut links = Vec::new();
        let base = self.root.join(top);
        if !Self::real_dir(&base)? {
            return Ok((items, links));
        }
        let sha = base.join("sha256");
        for (bucket, name, kind) in Self::entries(&sha)? {
            if !kind.is_dir() || name.len() != 2 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            for (path, file, kind) in Self::entries(&bucket)? {
                if !is_hex_digest(&file) {
                    continue;
                }
                if kind.is_symlink() {
                    links.push(path);
                    continue;
                }
                if !kind.is_file() {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    continue;
                };
                items.push(Item {
                    path,
                    hash: file,
                    len: meta.len(),
                    modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                });
            }
        }
        Ok((items, links))
    }

    /// Whether the store exists: `Ok(false)` when there is no `cache/` directory in the home.
    /// A collection looks first, so that it makes nothing and never takes a lock through a link.
    ///
    /// # Errors
    ///
    /// The store directory is a link or a file ([`super::codes::UNUSABLE`]): it is not read or
    /// removed through.
    pub fn exists(&self) -> Result<bool, Problem> {
        Self::real_dir(&self.root)
    }

    /// What the store holds, read without a lock.
    ///
    /// # Errors
    ///
    /// A directory of the store cannot be read, or is a link.
    pub fn usage(&self) -> Result<Usage, Problem> {
        if !Self::real_dir(&self.root)? {
            return Ok(Usage::default());
        }
        let (records, _) = self.items("ac")?;
        let (blobs, _) = self.items("cas")?;
        Ok(Usage {
            records: records.len() as u64,
            blobs: blobs.len() as u64,
            bytes: records
                .iter()
                .chain(&blobs)
                .fold(0_u64, |sum, item| sum.saturating_add(item.len)),
        })
    }

    /// Reads one record for the collection: what it reaches, when it can be used.
    fn read_for_gc(&self, item: Item) -> Seen {
        let blobs = (|| {
            if item.len > MAX_RECORD {
                return None;
            }
            let bytes = fs::read(&item.path).ok()?;
            let result = ActionResult::decode(bytes.as_slice()).ok()?;
            preimage_of(&result)?;
            let mut blobs = Vec::new();
            for digest in blobs_named(&result) {
                // A record that names a blob that is missing is not one a run could use.
                if !is_hex_digest(&digest.hash) || !self.has_blob(&digest) {
                    return None;
                }
                blobs.push((digest.hash, u64::try_from(digest.size_bytes).ok()?));
            }
            Some(blobs)
        })();
        Seen { item, blobs }
    }

    /// Removes one file of the store, which may be read-only. A link is removed as a name.
    fn remove_name(path: &Path) -> bool {
        // Only a file may need its permission back (Windows refuses to remove a read-only one);
        // never a link: changing the permission of a link changes its target's.
        if cfg!(not(unix))
            && fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
        {
            make_writable(path);
        }
        match fs::remove_file(path) {
            Ok(()) => true,
            Err(error) => error.kind() == ErrorKind::NotFound,
        }
    }

    /// Removes records, least recently used first, until what the kept ones reach fits in
    /// `max_bytes`, then every blob no kept record reaches, the `last/` entries without a record,
    /// the counters older than 90 days and the temporary names older than an hour. `lock` must be
    /// the exclusive lock.
    ///
    /// A record that cannot be removed keeps its blobs. A name that cannot be removed is counted
    /// in `failed` and the collection goes on.
    ///
    /// # Errors
    ///
    /// `lock` is not exclusive, or a directory of the store is a link or cannot be read.
    pub fn gc(&self, lock: &Lock, max_bytes: u64, now: SystemTime) -> Result<Collected, Problem> {
        if !lock.is_exclusive() {
            return Err(Problem::unusable(
                "a collection needs the exclusive lock of the store",
            ));
        }
        let mut done = Collected::default();
        if !Self::real_dir(&self.root)? {
            return Ok(done);
        }
        // The records, the newest use first.
        let (items, record_links) = self.items("ac")?;
        let mut seen: Vec<Seen> = items
            .into_iter()
            .map(|item| self.read_for_gc(item))
            .collect();
        seen.sort_by(|a, b| {
            b.item
                .modified
                .cmp(&a.item.modified)
                .then_with(|| a.item.hash.cmp(&b.item.hash))
        });
        // The most recently used records that fit, with the blobs they reach counted once.
        let mut reached: HashMap<String, u64> = HashMap::new();
        let mut total: u64 = 0;
        let mut keep = vec![false; seen.len()];
        let mut full = false;
        for (index, record) in seen.iter().enumerate() {
            let Some(blobs) = record.blobs.as_ref() else {
                continue;
            };
            if full {
                break;
            }
            let added = blobs
                .iter()
                .filter(|(hash, _)| !reached.contains_key(hash))
                .fold(record.item.len, |sum, (_, size)| sum.saturating_add(*size));
            if total.saturating_add(added) > max_bytes {
                full = true;
                continue;
            }
            total = total.saturating_add(added);
            for (hash, size) in blobs {
                reached.insert(hash.clone(), *size);
            }
            if let Some(slot) = keep.get_mut(index) {
                *slot = true;
            }
        }
        // Remove what is not kept, records first: no record names a blob that is gone.
        for (record, kept) in seen.iter().zip(&keep) {
            if *kept {
                continue;
            }
            if Self::remove_name(&record.item.path) {
                done.records += 1;
                done.bytes = done.bytes.saturating_add(record.item.len);
                self.hook(Stage::GcRecordRemoved)?;
            } else {
                done.failed += 1;
                // It stays, and so does what it reaches.
                for (hash, size) in record.blobs.iter().flatten() {
                    reached.insert(hash.clone(), *size);
                }
            }
        }
        for path in &record_links {
            if !Self::remove_name(path) {
                done.failed += 1;
            }
        }
        // The blobs no kept record reaches.
        let (blobs, blob_links) = self.items("cas")?;
        for blob in blobs {
            if reached.contains_key(&blob.hash) {
                continue;
            }
            if Self::remove_name(&blob.path) {
                done.blobs += 1;
                done.bytes = done.bytes.saturating_add(blob.len);
                self.hook(Stage::GcBlobRemoved)?;
            } else {
                done.failed += 1;
            }
        }
        for path in &blob_links {
            if !Self::remove_name(path) {
                done.failed += 1;
            }
        }
        for top in ["ac", "cas"] {
            self.remove_empty_buckets(top);
        }
        self.sweep_last(&mut done)?;
        self.sweep_old(&mut done, now)?;
        done.after = self.usage()?;
        Ok(done)
    }

    /// Removes the directories of `ac/sha256` or `cas/sha256` that hold nothing.
    fn remove_empty_buckets(&self, top: &str) {
        let sha = self.root.join(top).join("sha256");
        if let Ok(entries) = Self::entries(&sha) {
            for (path, name, kind) in entries {
                if kind.is_dir() && name.len() == 2 {
                    fs::remove_dir(path).ok();
                }
            }
        }
    }

    /// Removes the `last/` entries whose record is gone, or that do not hold a key.
    fn sweep_last(&self, done: &mut Collected) -> Result<(), Problem> {
        let dir = self.root.join("last");
        let mut records: HashSet<String> = HashSet::new();
        let (items, _) = self.items("ac")?;
        for item in items {
            records.insert(item.hash);
        }
        for (path, name, kind) in Self::entries(&dir)? {
            if !is_hex_digest(&name) {
                continue;
            }
            let Some(sum) = Sum::from_hex(&name) else {
                continue;
            };
            let live = kind.is_file()
                && self
                    .read_last(&sum)
                    .is_some_and(|key| records.contains(&key.hex()));
            if live {
                continue;
            }
            if Self::remove_name(&path) {
                done.last += 1;
            } else {
                done.failed += 1;
            }
        }
        Ok(())
    }

    /// Removes the counters older than 90 days and the temporary names older than an hour.
    fn sweep_old(&self, done: &mut Collected, now: SystemTime) -> Result<(), Problem> {
        let older = |path: &Path, age: Duration| {
            fs::symlink_metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|old| old > age)
        };
        for (path, _, kind) in Self::entries(&self.root.join("stats"))? {
            if (kind.is_file() || kind.is_symlink()) && older(&path, STATS_AGE) {
                if Self::remove_name(&path) {
                    done.stats += 1;
                } else {
                    done.failed += 1;
                }
            }
        }
        for (path, _, kind) in Self::entries(&self.root.join("tmp"))? {
            if (kind.is_file() || kind.is_symlink()) && older(&path, TMP_AGE) {
                if Self::remove_name(&path) {
                    done.temporary += 1;
                } else {
                    done.failed += 1;
                }
            }
        }
        Ok(())
    }
}
