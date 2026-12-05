//! Milestone S1 of MIS-0067: the stat cache and its file.
//!
//! - a round trip keeps every entry; a truncated, empty, corrupt or unknown-version file is
//!   ignored (an empty cache), never an error;
//! - a digest is trusted only when the size, the two times, the inode and the device are the
//!   ones it was recorded with, and the file was stable for 2 s before it was hashed (the
//!   "racy clean" rule of git): a file modified within 2 s of being hashed, and a time in the
//!   future, are never trusted;
//! - the file is replaced atomically: a reader never sees a torn file;
//! - the file of a worktree is `meta/stat/<sha256 of the root>` under the home.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use codebase_cache::key::Sum;
use codebase_cache::stat::{Stamp, StatCache};

type Test = Result<(), Box<dyn Error>>;

const SECOND: i64 = 1_000_000_000;

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let path = std::env::temp_dir().join(format!(
            "cbs-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn stamp() -> Stamp {
    Stamp {
        size: 12,
        mtime_ns: 100 * SECOND,
        ctime_ns: 101 * SECOND,
        inode: 77,
        device: 5,
    }
}

/// A cache holding `path` with the stamp above, hashed at 200 s (stable for 99 s).
fn one(path: &str) -> StatCache {
    let mut cache = StatCache::new();
    cache.record(path, stamp(), 200 * SECOND, Sum::of(path.as_bytes()));
    cache
}

#[test]
fn a_round_trip_keeps_every_entry() {
    let mut cache = StatCache::new();
    for (position, path) in ["a/x.txt", "b y", "ü/é", "z"].iter().enumerate() {
        let mut stamp = stamp();
        stamp.size += position as u64;
        cache.record(path, stamp, 200 * SECOND, Sum::of(path.as_bytes()));
    }
    let again = StatCache::decode(&cache.encode());
    assert_eq!(again.len(), 4);
    for (position, path) in ["a/x.txt", "b y", "ü/é", "z"].iter().enumerate() {
        let mut stamp = stamp();
        stamp.size += position as u64;
        assert_eq!(again.trusted(path, &stamp), Some(Sum::of(path.as_bytes())));
    }
    // The same entries give the same bytes, whatever the order they were recorded in.
    let mut reversed = StatCache::new();
    for (position, path) in ["a/x.txt", "b y", "ü/é", "z"].iter().enumerate().rev() {
        let mut stamp = stamp();
        stamp.size += position as u64;
        reversed.record(path, stamp, 200 * SECOND, Sum::of(path.as_bytes()));
    }
    assert_eq!(reversed.encode(), cache.encode());
}

#[test]
fn a_file_that_is_cut_empty_corrupt_or_of_another_version_is_ignored() {
    let bytes = one("a").encode();
    assert!(bytes.len() > 40, "{}", bytes.len());
    assert_eq!(StatCache::decode(&bytes).len(), 1);
    assert!(StatCache::decode(&[]).is_empty());
    for length in 0..bytes.len() {
        assert!(
            StatCache::decode(bytes.get(..length).unwrap_or(&[])).is_empty(),
            "cut at {length}"
        );
    }
    // Every single flipped byte is caught, the version and the checksum included.
    for position in 0..bytes.len() {
        let mut broken = bytes.clone();
        if let Some(byte) = broken.get_mut(position) {
            *byte ^= 0x01;
        }
        assert!(StatCache::decode(&broken).is_empty(), "flipped {position}");
    }
    // Extra bytes at the end are not a file this version wrote.
    let mut long = bytes.clone();
    long.push(0);
    assert!(StatCache::decode(&long).is_empty());
    assert!(StatCache::decode(b"not a stat cache at all, but long enough to be read").is_empty());
}

#[test]
fn another_version_is_ignored_even_when_its_checksum_is_right() {
    // The version is the four bytes after the 8 of the magic.
    let mut bytes = one("a").encode();
    let body = bytes.len() - 32;
    if let Some(version) = bytes.get_mut(8..12) {
        version.copy_from_slice(&2_u32.to_le_bytes());
    }
    let sum = Sum::of(bytes.get(..body).unwrap_or(&[]));
    if let Some(tail) = bytes.get_mut(body..) {
        tail.copy_from_slice(&sum.0);
    }
    assert!(StatCache::decode(&bytes).is_empty());
}

#[test]
fn a_changed_size_time_inode_or_device_is_not_trusted() {
    let cache = one("a");
    assert!(cache.trusted("a", &stamp()).is_some());
    assert!(cache.trusted("b", &stamp()).is_none());
    let mut other = stamp();
    other.size += 1;
    assert!(cache.trusted("a", &other).is_none(), "size");
    let mut other = stamp();
    other.mtime_ns += 1;
    assert!(cache.trusted("a", &other).is_none(), "mtime");
    let mut other = stamp();
    other.ctime_ns += 1;
    assert!(cache.trusted("a", &other).is_none(), "ctime");
    let mut other = stamp();
    other.ctime_ns -= 1;
    assert!(cache.trusted("a", &other).is_none(), "ctime earlier");
    let mut other = stamp();
    other.inode += 1;
    assert!(cache.trusted("a", &other).is_none(), "inode");
    let mut other = stamp();
    other.device += 1;
    assert!(cache.trusted("a", &other).is_none(), "device");
}

#[test]
fn a_file_stable_for_under_two_seconds_is_not_trusted() {
    let stable = |recorded: i64| {
        let mut cache = StatCache::new();
        cache.record("a", stamp(), recorded, Sum::of(b"a"));
        cache.trusted("a", &stamp()).is_some()
    };
    // The later of the two times, here the ctime, 101 s.
    assert!(!stable(101 * SECOND), "hashed at the very tick");
    assert!(!stable(102 * SECOND), "hashed 1 s after");
    assert!(!stable(103 * SECOND - 1), "hashed 1 ns short of 2 s");
    assert!(stable(103 * SECOND), "hashed 2 s after");
    assert!(stable(500 * SECOND));
    // The mtime later than the ctime counts as well.
    let mut cache = StatCache::new();
    let mut late = stamp();
    late.mtime_ns = 150 * SECOND;
    cache.record("a", late, 151 * SECOND, Sum::of(b"a"));
    assert!(cache.trusted("a", &late).is_none());
    cache.record("a", late, 152 * SECOND, Sum::of(b"a"));
    assert!(cache.trusted("a", &late).is_some());
}

#[test]
fn a_time_in_the_future_is_never_trusted() {
    let mut cache = StatCache::new();
    let mut future = stamp();
    future.mtime_ns = 900 * SECOND;
    cache.record("a", future, 200 * SECOND, Sum::of(b"a"));
    assert!(cache.trusted("a", &future).is_none());
    let mut future = stamp();
    future.ctime_ns = 900 * SECOND;
    cache.record("b", future, 200 * SECOND, Sum::of(b"b"));
    assert!(cache.trusted("b", &future).is_none());
    // Nor survives a round trip as trusted.
    let again = StatCache::decode(&cache.encode());
    assert!(again.trusted("a", &future).is_none());
}

#[test]
fn recording_again_replaces_the_entry_and_the_change_is_known() {
    let mut cache = StatCache::new();
    assert!(!cache.changed());
    cache.record("a", stamp(), 102 * SECOND, Sum::of(b"1"));
    assert!(cache.changed());
    assert!(cache.trusted("a", &stamp()).is_none());
    // Loaded, it is not changed until something is recorded.
    let mut loaded = StatCache::decode(&cache.encode());
    assert!(!loaded.changed());
    loaded.record("a", stamp(), 300 * SECOND, Sum::of(b"2"));
    assert!(loaded.changed());
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded.trusted("a", &stamp()), Some(Sum::of(b"2")));
}

#[test]
fn entries_that_are_not_kept_are_dropped_and_the_change_is_known() {
    let mut cache = one("a");
    cache.record("b", stamp(), 200 * SECOND, Sum::of(b"b"));
    let mut loaded = StatCache::decode(&cache.encode());
    loaded.retain(|path| path == "a" || path == "b");
    assert!(!loaded.changed());
    loaded.retain(|path| path == "a");
    assert!(loaded.changed());
    assert_eq!(loaded.len(), 1);
    assert!(loaded.trusted("b", &stamp()).is_none());
}

#[test]
fn the_file_is_saved_loaded_and_replaced() -> Test {
    let scratch = Scratch::new("save")?;
    let file = scratch.0.join("meta/stat/abc");
    // Missing, unreadable and empty files are an empty cache.
    assert!(StatCache::load(&file).is_empty());
    fs::create_dir_all(scratch.0.join("meta/stat"))?;
    fs::write(&file, b"")?;
    assert!(StatCache::load(&file).is_empty());
    fs::write(
        &file,
        b"garbage garbage garbage garbage garbage garbage garbage",
    )?;
    assert!(StatCache::load(&file).is_empty());
    // The directory is made.
    let deeper = scratch.0.join("x/y/z");
    one("a").save(&deeper)?;
    assert_eq!(StatCache::load(&deeper).len(), 1);
    one("a").save(&file)?;
    assert_eq!(StatCache::load(&file).len(), 1);
    let mut more = one("a");
    more.record("b", stamp(), 200 * SECOND, Sum::of(b"b"));
    more.save(&file)?;
    assert_eq!(StatCache::load(&file).len(), 2);
    // No temporary name is left.
    let names: Vec<_> = fs::read_dir(scratch.0.join("meta/stat"))?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    Ok(())
}

#[test]
fn a_reader_never_sees_a_torn_file_while_writers_replace_it() -> Test {
    let scratch = Scratch::new("torn")?;
    let file = scratch.0.join("stat");
    let big = |tag: &str| {
        let mut cache = StatCache::new();
        for number in 0..400 {
            let path = format!("dir/{tag}/{number}");
            cache.record(&path, stamp(), 200 * SECOND, Sum::of(path.as_bytes()));
        }
        cache
    };
    big("a").save(&file)?;
    let stop = Arc::new(AtomicBool::new(false));
    let mut writers = Vec::new();
    for tag in ["a", "b", "c"] {
        let (file, stop) = (file.clone(), Arc::clone(&stop));
        writers.push(std::thread::spawn(move || {
            let cache = big(tag);
            while !stop.load(Ordering::Relaxed) {
                if cache.save(&file).is_err() {
                    return false;
                }
            }
            true
        }));
    }
    for _ in 0..300 {
        // A file is whole or it is not read: never a part of two.
        assert_eq!(StatCache::load(&file).len(), 400);
    }
    stop.store(true, Ordering::Relaxed);
    for writer in writers {
        assert!(writer.join().map_err(|_| "a writer panicked")?);
    }
    Ok(())
}

#[test]
fn the_file_of_a_worktree_is_named_by_the_digest_of_its_root() {
    let home = PathBuf::from("/h/home");
    let root = PathBuf::from("/work/tree");
    let file = StatCache::file_for(&home, &root);
    assert_eq!(
        file,
        home.join("meta")
            .join("stat")
            .join(Sum::of(b"/work/tree").hex())
    );
    assert_ne!(
        file,
        StatCache::file_for(&home, &PathBuf::from("/work/other"))
    );
}
