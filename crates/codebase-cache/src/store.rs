//! The local task store (MIS-0055, DEC-0061): `$CODEBASE_HOME/cache`, content-addressed blobs and
//! records, written so that a crash leaves only temporary names and orphan blobs, read so that
//! every blob is verified, and shared by every worktree of the machine.
//!
//! ```text
//! cache/
//!   cas/sha256/<2>/<64>    blobs: output files, logs, key preimages; read-only
//!   ac/sha256/<2>/<64>     records (`ActionResult`), named by the task key
//!   last/<64>              the key of the last record a task of a worktree used
//!   tmp/                   writes in progress
//!   .locks/store.lock      shared by every run, exclusive for gc (MIS-0056)
//! ```
//!
//! A path of the store is built from a digest or a fixed name, nothing else: a digest read from
//! a record is checked to be 64 lower-case hex digits before it names a file, and every
//! directory below `cache/` is checked not to be a link before something is written in it, so a
//! planted link is never written through.
//!
//! This module reads and writes files under the cache directory and nothing else: no process, no
//! network. `key` and `record` stay pure.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use prost::Message;

use crate::key::{Hasher, Sum};
use crate::record::{ActionResult, Any, Digest, ExecutedActionMetadata};

/// The codes of the store, from `CBK-0605`, described once in `docs/cache.md`.
pub mod codes {
    /// The store cannot be used: a directory or a file of it cannot be made, written or locked,
    /// or a link stands where the store expects a directory.
    pub const UNUSABLE: &str = "CBK-0605";
    /// A record or a blob is corrupt or missing: it was removed and the task runs.
    pub const CORRUPT: &str = "CBK-0606";
    /// A record was refused (a path or a link it holds could leave the project): removed.
    pub const REFUSED: &str = "CBK-0607";
    /// The outputs of a task could not be captured: nothing was stored.
    pub const CAPTURE_FAILED: &str = "CBK-0608";
    /// The outputs of a task are over the bounds of a record: nothing was stored.
    pub const LIMITS: &str = "CBK-0609";
    /// The store is in use: a collection waited ten minutes for the lock and did not get it.
    pub const BUSY: &str = "CBK-0610";
    /// `cache verify` found a task whose outputs are not what its record says.
    pub const NOT_REPRODUCIBLE: &str = "CBK-0611";
    /// `cache verify` could not re-run a task: nothing is said of its record.
    pub const NOT_RERUN: &str = "CBK-0612";

    /// Every code of the cache from MIS-0055, in order.
    pub const ALL: [&str; 8] = [
        UNUSABLE,
        CORRUPT,
        REFUSED,
        CAPTURE_FAILED,
        LIMITS,
        BUSY,
        NOT_REPRODUCIBLE,
        NOT_RERUN,
    ];
}

/// What went wrong, with its code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: &'static str,
    pub what: String,
}

impl Problem {
    pub(crate) fn new(code: &'static str, what: impl Into<String>) -> Self {
        Self {
            code,
            what: what.into(),
        }
    }

    fn unusable(what: impl Into<String>) -> Self {
        Self::new(codes::UNUSABLE, what)
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.what)
    }
}

impl std::error::Error for Problem {}

/// The moments of a write at which a test may hold or stop the writer, or make it fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A blob is written under `tmp/` and synced, not yet named.
    BlobSynced,
    /// A blob has been renamed to its name.
    BlobRenamed,
    /// A record is written under `tmp/` and synced, not yet named.
    RecordSynced,
    /// A record has been renamed to its name.
    RecordRenamed,
    /// A collection removed one record (not in [`Stage::ALL`], which lists the stages of a
    /// write).
    GcRecordRemoved,
    /// A collection removed one blob.
    GcBlobRemoved,
}

impl Stage {
    /// Every stage, in the order of a store.
    pub const ALL: [Self; 4] = [
        Self::BlobSynced,
        Self::BlobRenamed,
        Self::RecordSynced,
        Self::RecordRenamed,
    ];
}

/// What the store is given besides a home.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Called at each [`Stage`]; an `Err` makes the write fail with that text (a full disk).
    /// For tests only: `None` in every production path.
    #[doc(hidden)]
    pub test_hook: Option<fn(Stage) -> Result<(), String>>,
}

/// Why a blob could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlobError {
    /// No such blob, or not a regular file of the size its digest says.
    Missing,
    /// The bytes do not match the digest, or the digest is not one.
    Corrupt(String),
    /// The disk refused.
    Io(String),
}

impl std::fmt::Display for BlobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "the blob is missing"),
            Self::Corrupt(why) | Self::Io(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for BlobError {}

/// What the store holds for a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// No record.
    Miss,
    /// A record whose every blob exists and whose preimage matches the key.
    Hit(Box<ActionResult>),
    /// A record that cannot be used: it was removed. The problem says why.
    Bad(Problem),
}

/// The store lock, shared, held until it is dropped. The system releases it when the process
/// ends, however it ends.
pub struct Lock {
    _file: File,
    exclusive: bool,
}

impl Lock {
    /// Whether the lock is the collection's: no run holds the store while it is.
    #[must_use]
    pub fn is_exclusive(&self) -> bool {
        self.exclusive
    }
}

/// The `type_url` of the `Any` of `auxiliary_metadata` that names the preimage blob of the key.
pub const PREIMAGE_TYPE_URL: &str = "type.codebase.dev/key-preimage";
/// The `type_url` of the `Any` that holds [`LogSegments`].
pub const LOG_SEGMENTS_TYPE_URL: &str = "type.codebase.dev/log-segments";

/// Where the output of each process of a task ends in the one blob of its standard output (and
/// of its standard error), so that a replay prints what the run printed, line by line: the last
/// line of a process is completed before the next process starts.
#[derive(Clone, PartialEq, Message)]
pub struct LogSegments {
    #[prost(uint64, repeated, tag = "1")]
    pub stdout: Vec<u64>,
    #[prost(uint64, repeated, tag = "2")]
    pub stderr: Vec<u64>,
}

/// Names the preimage blob in `result`.
pub fn set_preimage(result: &mut ActionResult, digest: &Digest) {
    push_any(result, PREIMAGE_TYPE_URL, digest.encode_to_vec());
}

/// The preimage blob `result` names.
#[must_use]
pub fn preimage_of(result: &ActionResult) -> Option<Digest> {
    let value = any_of(result, PREIMAGE_TYPE_URL)?;
    Digest::decode(value.as_slice()).ok()
}

/// Records the segments of the logs in `result`.
pub fn set_log_segments(result: &mut ActionResult, segments: &LogSegments) {
    push_any(result, LOG_SEGMENTS_TYPE_URL, segments.encode_to_vec());
}

/// The segments of the logs `result` records; none when it holds none.
#[must_use]
pub fn log_segments_of(result: &ActionResult) -> Option<LogSegments> {
    let value = any_of(result, LOG_SEGMENTS_TYPE_URL)?;
    LogSegments::decode(value.as_slice()).ok()
}

fn push_any(result: &mut ActionResult, type_url: &str, value: Vec<u8>) {
    let metadata = result
        .execution_metadata
        .get_or_insert_with(ExecutedActionMetadata::default);
    metadata
        .auxiliary_metadata
        .retain(|a| a.type_url != type_url);
    metadata.auxiliary_metadata.push(Any {
        type_url: type_url.to_owned(),
        value,
    });
}

fn any_of(result: &ActionResult, type_url: &str) -> Option<Vec<u8>> {
    result
        .execution_metadata
        .as_ref()?
        .auxiliary_metadata
        .iter()
        .find(|a| a.type_url == type_url)
        .map(|a| a.value.clone())
}

/// Every blob a record names: its files, its logs, its directories' trees and its preimage.
#[must_use]
pub fn blobs_named(result: &ActionResult) -> Vec<Digest> {
    let mut out: Vec<Digest> = result
        .output_files
        .iter()
        .filter_map(|file| file.digest.clone())
        .collect();
    out.extend(result.stdout_digest.clone());
    out.extend(result.stderr_digest.clone());
    out.extend(
        result
            .output_directories
            .iter()
            .filter_map(|dir| dir.tree_digest.clone()),
    );
    out.extend(preimage_of(result));
    out
}

/// Makes one directory, readable by its owner only (Unix), whatever the umask.
fn make_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
    }
}

/// Lets the owner write the file again (a blob is read-only once named): removing it needs that
/// on some systems.
fn make_writable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o644)).ok();
    }
    #[cfg(not(unix))]
    {
        if let Ok(meta) = fs::metadata(path) {
            let mut permissions = meta.permissions();
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions).ok();
        }
    }
}

/// The size the store may hold unless `[cache] max_size` of `config.toml` says otherwise (DEC-0061
/// 6): 10 GiB.
pub const DEFAULT_MAX_BYTES: u64 = 10 * 1024 * 1024 * 1024;

/// Whether `text` is 64 lower-case hex digits: the only thing a path of the store is made of.
#[must_use]
pub fn is_hex_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The most a record file may hold.
const MAX_RECORD: u64 = 16 * 1024 * 1024;
/// The most the preimage blob of a key may hold.
const MAX_PREIMAGE: u64 = 16 * 1024 * 1024;
/// The most bytes a tree blob may hold when it is read.
const MAX_TREE_BYTES: u64 = 16 * 1024 * 1024;

mod gc;
pub mod stats;

pub use gc::{Collected, Usage};

/// Why a lock was not taken.
enum Locking {
    /// It was not free for this many seconds.
    Busy(u64),
    Failed(Problem),
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The store of a home.
#[derive(Clone, Debug)]
pub struct Store {
    /// `<home>/cache`.
    root: PathBuf,
    options: Options,
}

impl Store {
    /// The store of `home`. Nothing is read or made yet.
    ///
    /// # Errors
    ///
    /// The home is not an absolute path ([`codes::UNUSABLE`]; the binary reads the home with
    /// `codebase-store`, which refuses such a path first, `docs/store.md`).
    pub fn new(home: &Path, options: Options) -> Result<Self, Problem> {
        if !home.is_absolute() {
            return Err(Problem::new(
                codes::UNUSABLE,
                "the home of the store is not an absolute path: a relative one would move with the current directory, and two runs would use two stores",
            ));
        }
        Ok(Self {
            root: home.join("cache"),
            options,
        })
    }

    /// `<home>/cache`.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn hook(&self, stage: Stage) -> Result<(), Problem> {
        match self.options.test_hook {
            Some(hook) => hook(stage)
                .map_err(|why| Problem::unusable(format!("a write failed at {stage:?}: {why}"))),
            None => Ok(()),
        }
    }

    /// `<root>/<parts...>`, each directory made when missing and checked not to be a link.
    fn ensure_dir(&self, parts: &[&str]) -> Result<PathBuf, Problem> {
        let root = || match make_private_dir(&self.root) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            other => other,
        };
        let made = match self.root.parent() {
            Some(home) => fs::create_dir_all(home).and_then(|()| root()),
            None => root(),
        };
        made.map_err(|error| {
            Problem::unusable(format!(
                "the store directory `{}` cannot be made: {error}",
                self.root.display()
            ))
        })?;
        let mut path = self.root.clone();
        for part in parts {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.file_type().is_dir() => {}
                Ok(_) => {
                    return Err(Problem::unusable(format!(
                        "`{}` is a link or a file where the store expects a directory: nothing was written through it",
                        path.display()
                    )));
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    match make_private_dir(&path) {
                        Ok(()) => {}
                        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                            // Made by another process meanwhile: it must be a real directory.
                            let real = fs::symlink_metadata(&path)
                                .is_ok_and(|meta| meta.file_type().is_dir());
                            if !real {
                                return Err(Problem::unusable(format!(
                                    "`{}` is a link or a file where the store expects a directory",
                                    path.display()
                                )));
                            }
                        }
                        Err(error) => {
                            return Err(Problem::unusable(format!(
                                "`{}` cannot be made: {error}",
                                path.display()
                            )));
                        }
                    }
                }
                Err(error) => {
                    return Err(Problem::unusable(format!(
                        "`{}` cannot be read: {error}",
                        path.display()
                    )));
                }
            }
        }
        Ok(path)
    }

    /// The store lock, shared, waiting up to `wait` while a collection holds it.
    ///
    /// # Errors
    ///
    /// The lock file cannot be made or opened, or a collection held it for the whole wait.
    pub fn lock_shared(&self, wait: Duration) -> Result<Lock, Problem> {
        self.lock_shared_noticing(wait, Duration::MAX, &mut || {})
    }

    /// As [`Store::lock_shared`], calling `notice` once when the wait has lasted `after`.
    ///
    /// # Errors
    ///
    /// As [`Store::lock_shared`].
    pub fn lock_shared_noticing(
        &self,
        wait: Duration,
        after: Duration,
        notice: &mut dyn FnMut(),
    ) -> Result<Lock, Problem> {
        self.lock(wait, after, notice, false)
            .map_err(|problem| match problem {
                Locking::Busy(waited) => Problem::unusable(format!(
                    "the store was being collected for more than {waited} s"
                )),
                Locking::Failed(problem) => problem,
            })
    }

    /// The store lock, exclusive, waiting up to `wait` for the runs that hold it shared (and for
    /// another collection): a collection runs alone.
    ///
    /// # Errors
    ///
    /// [`codes::BUSY`] after `wait`; the lock file cannot be made or opened.
    pub fn lock_exclusive(&self, wait: Duration) -> Result<Lock, Problem> {
        self.lock_exclusive_noticing(wait, Duration::MAX, &mut || {})
    }

    /// As [`Store::lock_exclusive`], calling `notice` once when the wait has lasted `after`.
    ///
    /// # Errors
    ///
    /// As [`Store::lock_exclusive`].
    pub fn lock_exclusive_noticing(
        &self,
        wait: Duration,
        after: Duration,
        notice: &mut dyn FnMut(),
    ) -> Result<Lock, Problem> {
        self.lock(wait, after, notice, true)
            .map_err(|problem| match problem {
                Locking::Busy(waited) => Problem::new(
                    codes::BUSY,
                    format!("the store is in use: its lock was not free after {waited} s"),
                ),
                Locking::Failed(problem) => problem,
            })
    }

    /// The store lock, exclusive, when it is free now; `None` when a run or another collection
    /// holds it.
    ///
    /// # Errors
    ///
    /// The lock file cannot be made or opened.
    pub fn try_lock_exclusive(&self) -> Result<Option<Lock>, Problem> {
        match self.lock(Duration::ZERO, Duration::MAX, &mut || {}, true) {
            Ok(lock) => Ok(Some(lock)),
            Err(Locking::Busy(_)) => Ok(None),
            Err(Locking::Failed(problem)) => Err(problem),
        }
    }

    fn lock(
        &self,
        wait: Duration,
        after: Duration,
        notice: &mut dyn FnMut(),
        exclusive: bool,
    ) -> Result<Lock, Locking> {
        let dir = self.ensure_dir(&[".locks"]).map_err(Locking::Failed)?;
        let path = dir.join("store.lock");
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_file() => {
                return Err(Locking::Failed(Problem::unusable(format!(
                    "`{}` is a link or not a file: the store lock is not taken through it",
                    path.display()
                ))));
            }
            Ok(_) | Err(_) => {}
        }
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(&path)
            .or_else(|_| File::open(&path))
            .map_err(|error| {
                Locking::Failed(Problem::unusable(format!(
                    "the store lock `{}` cannot be opened: {error}",
                    path.display()
                )))
            })?;
        let start = Instant::now();
        let mut told = false;
        loop {
            let taken = if exclusive {
                file.try_lock()
            } else {
                file.try_lock_shared()
            };
            match taken {
                Ok(()) => {
                    return Ok(Lock {
                        _file: file,
                        exclusive,
                    });
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => {
                    return Err(Locking::Failed(Problem::unusable(format!(
                        "the store lock `{}` cannot be taken: {error}",
                        path.display()
                    ))));
                }
            }
            let waited = start.elapsed();
            if !told && waited >= after {
                told = true;
                notice();
            }
            if waited >= wait {
                return Err(Locking::Busy(wait.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(25).min(wait.saturating_sub(waited)));
        }
    }

    /// The file that holds the blob `digest` when the store has it (`None` for something that
    /// is no digest, or a blob the store lacks): read-only use, for a transfer to a remote
    /// cache (MIS-0070).
    #[must_use]
    pub fn blob_file(&self, digest: &Digest) -> Option<PathBuf> {
        let path = self.blob_path(digest).ok()?;
        self.has_blob(digest).then_some(path)
    }

    fn blob_path(&self, digest: &Digest) -> Result<PathBuf, String> {
        if !is_hex_digest(&digest.hash) || digest.size_bytes < 0 {
            return Err(format!(
                "`{}` is not the digest of a blob",
                digest
                    .hash
                    .chars()
                    .take(80)
                    .collect::<String>()
                    .escape_debug()
            ));
        }
        let (two, _) = digest.hash.split_at(2);
        Ok(self
            .root
            .join("cas")
            .join("sha256")
            .join(two)
            .join(&digest.hash))
    }

    fn record_path(&self, key: &Sum) -> PathBuf {
        let hex = key.hex();
        let two = hex.get(..2).unwrap_or("00").to_owned();
        self.root.join("ac").join("sha256").join(two).join(hex)
    }

    fn tmp_file(&self) -> Result<(PathBuf, File), Problem> {
        let dir = self.ensure_dir(&["tmp"])?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name = format!(
            "{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = dir.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(&path).map_err(|error| {
            Problem::unusable(format!(
                "a temporary file `{}` cannot be made: {error}",
                path.display()
            ))
        })?;
        Ok((path, file))
    }

    /// Writes `bytes` as a blob.
    ///
    /// # Errors
    ///
    /// The disk refuses ([`codes::UNUSABLE`]).
    pub fn put_bytes(&self, bytes: &[u8]) -> Result<Digest, Problem> {
        let mut from = bytes;
        self.put_reader(&mut from, u64::MAX)
    }

    /// Reads `from` to its end into a blob, hashing while it writes, at most `limit` bytes.
    ///
    /// # Errors
    ///
    /// The disk or `from` fails ([`codes::UNUSABLE`]), or `from` holds more than `limit`
    /// ([`codes::LIMITS`]); nothing is left under a final name.
    pub fn put_reader(&self, from: &mut dyn Read, limit: u64) -> Result<Digest, Problem> {
        let (tmp, mut file) = self.tmp_file()?;
        let written = self.fill(&tmp, &mut file, from, limit);
        match written {
            Ok(digest) => match self.name_blob(&tmp, &digest) {
                Ok(()) => Ok(digest),
                Err(problem) => {
                    fs::remove_file(&tmp).ok();
                    Err(problem)
                }
            },
            Err(problem) => {
                fs::remove_file(&tmp).ok();
                Err(problem)
            }
        }
    }

    fn fill(
        &self,
        tmp: &Path,
        file: &mut File,
        from: &mut dyn Read,
        limit: u64,
    ) -> Result<Digest, Problem> {
        let mut hasher = Hasher::new();
        let mut size: u64 = 0;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            let read = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => {
                    return Err(Problem::unusable(format!(
                        "a file cannot be read to be stored: {error}"
                    )));
                }
            };
            let chunk = buffer.get(..read).unwrap_or_default();
            size = size.saturating_add(read as u64);
            if size > limit {
                return Err(Problem::new(
                    codes::LIMITS,
                    "a file is larger than the bounds of a record",
                ));
            }
            hasher.update(chunk);
            file.write_all(chunk).map_err(|error| {
                Problem::unusable(format!("`{}` cannot be written: {error}", tmp.display()))
            })?;
        }
        file.sync_all().map_err(|error| {
            Problem::unusable(format!("`{}` cannot be synced: {error}", tmp.display()))
        })?;
        self.hook(Stage::BlobSynced)?;
        Ok(Digest {
            hash: hasher.finish().hex(),
            size_bytes: i64::try_from(size).unwrap_or(i64::MAX),
        })
    }

    fn name_blob(&self, tmp: &Path, digest: &Digest) -> Result<(), Problem> {
        let target = self.blob_path(digest).map_err(Problem::unusable)?;
        let (two, _) = digest.hash.split_at(2);
        self.ensure_dir(&["cas", "sha256", two])?;
        // The same digest is the same content: the file that is there is kept, unless it is
        // not what its name says (a truncated one), which the new one replaces.
        if self.has_blob(digest) {
            if self.verify_blob(digest).is_ok() {
                fs::remove_file(tmp).ok();
                return Ok(());
            }
            // The name is there with the right size and the bytes are not the content: what was
            // just written is, and takes its place.
            self.remove_blob(digest);
        }
        let mut permissions = fs::metadata(tmp)
            .map_err(|error| Problem::unusable(format!("`{}`: {error}", tmp.display())))?
            .permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(0o400);
        }
        #[cfg(not(unix))]
        permissions.set_readonly(true);
        fs::set_permissions(tmp, permissions).ok();
        if let Err(error) = fs::rename(tmp, &target) {
            // Another process named the same blob first (Windows does not replace a file).
            if self.has_blob(digest) && self.verify_blob(digest).is_ok() {
                fs::remove_file(tmp).ok();
                return Ok(());
            }
            return Err(Problem::unusable(format!(
                "`{}` cannot be named: {error}",
                target.display()
            )));
        }
        self.hook(Stage::BlobRenamed)
    }

    /// Whether the blob exists as a regular file of the size its digest says. Not verified.
    #[must_use]
    pub fn has_blob(&self, digest: &Digest) -> bool {
        let Ok(path) = self.blob_path(digest) else {
            return false;
        };
        fs::symlink_metadata(path).is_ok_and(|meta| {
            meta.file_type().is_file() && i64::try_from(meta.len()) == Ok(digest.size_bytes)
        })
    }

    /// Reads the blob and checks its size and its digest, writing nothing.
    ///
    /// # Errors
    ///
    /// As [`Store::copy_to`].
    pub fn verify_blob(&self, digest: &Digest) -> Result<(), BlobError> {
        self.copy_to(digest, &mut std::io::sink())
    }

    /// Copies the blob to `out`, verifying its digest and size while it copies. A caller that
    /// gets [`BlobError::Corrupt`] has written bad bytes to `out`, and removes them.
    ///
    /// # Errors
    ///
    /// The blob is missing or does not match its digest, or the disk refuses.
    pub fn copy_to(&self, digest: &Digest, out: &mut dyn Write) -> Result<(), BlobError> {
        let path = self.blob_path(digest).map_err(BlobError::Corrupt)?;
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return Err(BlobError::Missing),
            Err(error) => return Err(BlobError::Io(error.to_string())),
        };
        if !meta.file_type().is_file() {
            return Err(BlobError::Corrupt(
                "the blob is a link or not a file".to_owned(),
            ));
        }
        if i64::try_from(meta.len()) != Ok(digest.size_bytes) {
            return Err(BlobError::Corrupt(format!(
                "the blob holds {} bytes, its digest says {}",
                meta.len(),
                digest.size_bytes
            )));
        }
        let mut file = File::open(&path).map_err(|error| BlobError::Io(error.to_string()))?;
        let mut hasher = Hasher::new();
        let mut seen: u64 = 0;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            let read = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(BlobError::Io(error.to_string())),
            };
            let chunk = buffer.get(..read).unwrap_or_default();
            seen = seen.saturating_add(read as u64);
            // A file that grew since its size was read is not the blob.
            if seen > meta.len() {
                break;
            }
            hasher.update(chunk);
            out.write_all(chunk)
                .map_err(|error| BlobError::Io(error.to_string()))?;
        }
        if seen != meta.len() || hasher.finish().hex() != digest.hash {
            return Err(BlobError::Corrupt(
                "the bytes of the blob do not match its digest".to_owned(),
            ));
        }
        Ok(())
    }

    /// The bytes of a blob of at most `max` bytes, verified.
    ///
    /// # Errors
    ///
    /// As [`Store::copy_to`]; a blob over `max` is corrupt.
    pub fn read_bytes(&self, digest: &Digest, max: u64) -> Result<Vec<u8>, BlobError> {
        if u64::try_from(digest.size_bytes).is_ok_and(|size| size > max) {
            return Err(BlobError::Corrupt(
                "the blob is larger than it may be".to_owned(),
            ));
        }
        let mut out = Vec::new();
        self.copy_to(digest, &mut out)?;
        Ok(out)
    }

    /// Writes `tree` as a blob.
    ///
    /// # Errors
    ///
    /// The disk refuses ([`codes::UNUSABLE`]).
    pub fn put_tree(&self, tree: &crate::record::Tree) -> Result<Digest, Problem> {
        self.put_bytes(&tree.encode_to_vec())
    }

    /// The tree a blob holds, read verified.
    ///
    /// # Errors
    ///
    /// As [`Store::copy_to`]; bytes that are not a tree are corrupt.
    pub fn read_tree(&self, digest: &Digest) -> Result<crate::record::Tree, BlobError> {
        let bytes = self.read_bytes(digest, MAX_TREE_BYTES)?;
        crate::record::Tree::decode(bytes.as_slice())
            .map_err(|error| BlobError::Corrupt(format!("the blob is not a tree: {error}")))
    }

    /// Writes the record of `key`, once every blob it names is in place.
    ///
    /// # Errors
    ///
    /// A blob it names is missing, a digest is not one, or the disk refuses.
    pub fn put_record(&self, key: &Sum, result: &ActionResult) -> Result<(), Problem> {
        for digest in blobs_named(result) {
            if self.blob_path(&digest).is_err() || !self.has_blob(&digest) {
                return Err(Problem::unusable(
                    "a record is never written before every blob it names exists",
                ));
            }
        }
        let bytes = result.encode_to_vec();
        let (tmp, mut file) = self.tmp_file()?;
        let written = (|| {
            file.write_all(&bytes).map_err(|error| {
                Problem::unusable(format!("`{}` cannot be written: {error}", tmp.display()))
            })?;
            file.sync_all().map_err(|error| {
                Problem::unusable(format!("`{}` cannot be synced: {error}", tmp.display()))
            })?;
            self.hook(Stage::RecordSynced)?;
            let hex = key.hex();
            let (two, _) = hex.split_at(2);
            self.ensure_dir(&["ac", "sha256", two])?;
            let target = self.record_path(key);
            fs::rename(&tmp, &target).map_err(|error| {
                Problem::unusable(format!("`{}` cannot be named: {error}", target.display()))
            })?;
            self.hook(Stage::RecordRenamed)
        })();
        if written.is_err() {
            fs::remove_file(&tmp).ok();
        }
        written
    }

    /// The record of `key`, if there is a usable one. A record that is not usable is removed.
    #[must_use]
    pub fn find(&self, key: &Sum) -> Found {
        self.examine(key, true)
    }

    /// As [`Store::find`], changing nothing: a record that is not usable is reported and kept
    /// (`cache verify` and `--summarize` read the store and never write to it).
    #[must_use]
    pub fn peek(&self, key: &Sum) -> Found {
        self.examine(key, false)
    }

    /// The preimage of `key`, read verified from the record of `key`, when there is a usable
    /// record. Nothing is removed or written.
    #[must_use]
    pub fn preimage_of_key(&self, key: &Sum) -> Option<Vec<u8>> {
        let Found::Hit(record) = self.peek(key) else {
            return None;
        };
        self.read_bytes(&preimage_of(&record)?, MAX_PREIMAGE).ok()
    }

    fn examine(&self, key: &Sum, remove: bool) -> Found {
        let path = self.record_path(key);
        let short = key.hex().chars().take(12).collect::<String>();
        let bad = |why: &str| {
            if remove {
                fs::remove_file(&path).ok();
            }
            Found::Bad(Problem::new(
                codes::CORRUPT,
                format!(
                    "the record `{short}` {why}{}",
                    if remove { ": it was removed" } else { "" }
                ),
            ))
        };
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => return Found::Miss,
            Err(error) => {
                return Found::Bad(Problem::unusable(format!(
                    "the record `{short}` cannot be read: {error}"
                )));
            }
        };
        if !meta.file_type().is_file() || meta.len() > MAX_RECORD {
            return bad("is not a regular file of a record's size");
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Found::Miss,
            Err(error) => {
                return Found::Bad(Problem::unusable(format!(
                    "the record `{short}` cannot be read: {error}"
                )));
            }
        };
        let Ok(result) = ActionResult::decode(bytes.as_slice()) else {
            return bad("cannot be decoded");
        };
        let Some(preimage) = preimage_of(&result) else {
            return bad("does not name the preimage of its key");
        };
        for digest in blobs_named(&result) {
            if self.blob_path(&digest).is_err() {
                return bad("names a blob that is no digest");
            }
            if !self.has_blob(&digest) {
                return bad("names a blob that is missing or truncated");
            }
        }
        match self.read_bytes(&preimage, MAX_PREIMAGE) {
            Ok(bytes) if Sum::of(&bytes) == *key => {}
            Ok(_) => return bad("holds a preimage that is not the one of its key"),
            Err(BlobError::Io(why)) => {
                return Found::Bad(Problem::unusable(format!(
                    "the preimage of `{short}` cannot be read: {why}"
                )));
            }
            Err(BlobError::Missing | BlobError::Corrupt(_)) => {
                if remove {
                    self.remove_blob(&preimage);
                }
                return bad("holds a preimage that is missing or corrupt");
            }
        }
        Found::Hit(Box::new(result))
    }

    /// Removes the record of `key` and, when it is given, the blob that failed to verify.
    pub fn discard(&self, key: &Sum, blob: Option<&Digest>) {
        fs::remove_file(self.record_path(key)).ok();
        if let Some(digest) = blob {
            self.remove_blob(digest);
        }
    }

    fn remove_blob(&self, digest: &Digest) {
        let Ok(path) = self.blob_path(digest) else {
            return;
        };
        if fs::symlink_metadata(&path).is_err() {
            return;
        }
        make_writable(&path);
        fs::remove_file(&path).ok();
    }

    /// Sets the modification time of the record of `key` to now: its last use (DEC-0061 5).
    /// A record the owner can only read (mode 0400) is touched all the same: setting a time
    /// needs the owner, not the write permission, on Unix.
    pub fn touch(&self, key: &Sum) {
        let path = self.record_path(key);
        if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_file()) {
            return;
        }
        let now = SystemTime::now();
        let done = File::open(&path).and_then(|file| file.set_modified(now));
        if done.is_err()
            && let Ok(file) = OpenOptions::new().write(true).open(&path)
        {
            file.set_modified(now).ok();
        }
    }

    /// Records that the task named `name` (a digest of the worktree and the task) last used the
    /// record of `key`: `last/<name>` holds the key.
    ///
    /// # Errors
    ///
    /// The disk refuses.
    pub fn write_last(&self, name: &Sum, key: &Sum) -> Result<(), Problem> {
        let dir = self.ensure_dir(&["last"])?;
        let (tmp, mut file) = self.tmp_file()?;
        let done = file
            .write_all(format!("{}\n", key.hex()).as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&tmp, dir.join(name.hex())));
        if let Err(error) = done {
            fs::remove_file(&tmp).ok();
            return Err(Problem::unusable(format!(
                "`last/{}` cannot be written: {error}",
                name.hex()
            )));
        }
        Ok(())
    }

    /// The key `last/<name>` holds, when there is one.
    #[must_use]
    pub fn read_last(&self, name: &Sum) -> Option<Sum> {
        let path = self.root.join("last").join(name.hex());
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.file_type().is_file() || meta.len() > 256 {
            return None;
        }
        Sum::from_hex(fs::read_to_string(path).ok()?.trim())
    }
}
