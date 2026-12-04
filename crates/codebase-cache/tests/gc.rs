//! Milestone J2 of MIS-0056 (DEC-0061 6): the collection of the store.
//!
//! - a store over its limit keeps the most recently used records and every blob they reach,
//!   removes the rest, the orphan blobs and the old temporary names, and fits the limit; a blob
//!   two records reach stays while one of them is kept;
//! - `0` empties it, `releases/` and the lock are not touched, nothing outside `cache/` is;
//! - a record that is corrupt or names a missing blob is removed, a link planted in the store is
//!   never followed, and a store whose directory is a link is refused;
//! - it needs the exclusive lock, which a run's shared lock denies, and 200 rounds of collection
//!   started while a reader holds the lock never remove a blob the reader reads;
//! - a collection killed after any step leaves a store where no record names a missing blob;
//! - sizes are read and written as `docs/resources.md` writes memory.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant, SystemTime};

use codebase_cache::key::Sum;
use codebase_cache::record::{ActionResult, Digest, OutputFile};
use codebase_cache::size;
use codebase_cache::store::{
    Found, Options, Stage, Store, blobs_named, codes, is_hex_digest, set_preimage,
};

type Test = Result<(), Box<dyn Error>>;

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let path = std::env::temp_dir().join(format!(
            "cbg-{label}-{}-{}",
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
        make_writable(&self.0);
        fs::remove_dir_all(&self.0).ok();
    }
}

fn make_writable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::symlink_metadata(path)
            && !meta.file_type().is_symlink()
        {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).ok();
            if meta.is_dir()
                && let Ok(entries) = fs::read_dir(path)
            {
                for entry in entries.flatten() {
                    make_writable(&entry.path());
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn store_in(home: &Path) -> Result<Store, Box<dyn Error>> {
    Ok(Store::new(home, Options::default())?)
}

/// A record of `seed`: its own blob of `size` bytes, a preimage and (when `shared` is given) a
/// blob other records reach too.
fn record(
    store: &Store,
    seed: u32,
    size: usize,
    shared: Option<&Digest>,
) -> Result<(Sum, ActionResult), Box<dyn Error>> {
    let preimage = format!("preimage of {seed}").into_bytes();
    let key = Sum::of(&preimage);
    let preimage_digest = store.put_bytes(&preimage)?;
    let mut own = vec![b'a'; size];
    own.extend_from_slice(seed.to_string().as_bytes());
    let own = store.put_bytes(&own)?;
    let mut files = vec![OutputFile {
        path: "out/own.bin".to_owned(),
        digest: Some(own),
        ..OutputFile::default()
    }];
    if let Some(shared) = shared {
        files.push(OutputFile {
            path: "out/shared.bin".to_owned(),
            digest: Some(shared.clone()),
            ..OutputFile::default()
        });
    }
    let mut result = ActionResult {
        output_files: files,
        stdout_digest: Some(store.put_bytes(b"log\n")?),
        ..ActionResult::default()
    };
    set_preimage(&mut result, &preimage_digest);
    store.put_record(&key, &result)?;
    Ok((key, result))
}

fn record_path(store: &Store, key: &Sum) -> PathBuf {
    let hex = key.hex();
    store
        .root()
        .join("ac/sha256")
        .join(hex.get(..2).unwrap_or("00"))
        .join(hex)
}

fn blob_path(store: &Store, digest: &Digest) -> PathBuf {
    store
        .root()
        .join("cas/sha256")
        .join(digest.hash.get(..2).unwrap_or("00"))
        .join(&digest.hash)
}

/// The record `age` seconds old, as a run that used it then would have left it.
fn age(store: &Store, key: &Sum, seconds: u64) -> Test {
    let file = fs::OpenOptions::new()
        .write(true)
        .open(record_path(store, key))?;
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))?;
    Ok(())
}

fn old_file(path: &Path, seconds: u64) -> Test {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))?;
    Ok(())
}

fn hit(store: &Store, key: &Sum) -> bool {
    matches!(store.peek(key), Found::Hit(_))
}

fn collect(store: &Store, max: u64) -> Result<codebase_cache::store::Collected, Box<dyn Error>> {
    let lock = store.lock_exclusive(Duration::from_secs(5))?;
    Ok(store.gc(&lock, max, SystemTime::now())?)
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => files_under(&path, out),
                Ok(_) => out.push(path),
                Err(_) => {}
            }
        }
    }
}

// ------------------------------------------------------------------------- sizes

#[test]
fn sizes_are_read_and_written_as_memory_is_in_the_resources_document() {
    assert_eq!(size::parse("0"), Some(0));
    assert_eq!(size::parse("0B"), Some(0));
    assert_eq!(size::parse("1B"), Some(1));
    assert_eq!(size::parse("10GiB"), Some(10 * 1024 * 1024 * 1024));
    assert_eq!(size::parse("512MB"), Some(512_000_000));
    assert_eq!(size::parse("3KiB"), Some(3072));
    assert_eq!(size::parse("2TB"), Some(2_000_000_000_000));
    for bad in [
        "",
        " 1B",
        "1B ",
        "01B",
        "00",
        "1",
        "10",
        "-1B",
        "1.5GiB",
        "GiB",
        "1gib",
        "1 GiB",
        "1XB",
        "1e3B",
        "18446744073709551616B",
        "99999999999999TiB",
        "+1B",
        "１B",
    ] {
        assert_eq!(size::parse(bad), None, "{bad:?}");
    }
    assert_eq!(size::parse("18446744073709551615B"), Some(u64::MAX));
}

#[test]
fn a_size_is_written_for_a_person_with_binary_units() {
    assert_eq!(size::human(0), "0 B");
    assert_eq!(size::human(1023), "1023 B");
    assert_eq!(size::human(1024), "1.0 KiB");
    assert_eq!(size::human(1536), "1.5 KiB");
    assert_eq!(size::human(10 * 1024 * 1024 * 1024), "10.0 GiB");
    assert!(size::human(u64::MAX).ends_with("EiB"));
}

// ------------------------------------------------------------------------- eviction

#[test]
fn a_store_over_its_limit_keeps_the_most_recently_used_records_and_what_they_reach() -> Test {
    let scratch = Scratch::new("lru")?;
    let store = store_in(&scratch.0)?;
    let mut keys = Vec::new();
    for seed in 0..6 {
        keys.push(record(&store, seed, 1000, None)?);
    }
    // Record 0 is the oldest and has just been hit, record 3 is the next oldest.
    for (index, (key, _)) in keys.iter().enumerate() {
        age(&store, key, 1000 - 100 * index as u64)?;
    }
    age(&store, &keys[0].0, 1)?;
    // An orphan blob, and a temporary name that is old and one that is not.
    let orphan = store.put_bytes(&vec![b'o'; 5000])?;
    let tmp = store.root().join("tmp");
    fs::create_dir_all(&tmp)?;
    fs::write(tmp.join("old"), "x")?;
    fs::write(tmp.join("new"), "x")?;
    old_file(&tmp.join("old"), 2 * 3600)?;

    let before = store.usage()?;
    // One log, shared by all, and for each record its own blob and its preimage.
    assert_eq!((before.records, before.blobs), (6, 6 * 2 + 1 + 1));
    // Room for three records of about 1,100 bytes each, not four.
    let limit = (before.bytes - 5000) * 3 / 6 + 200;
    let done = collect(&store, limit)?;
    assert_eq!(done.records, 3, "{done:?}");
    assert_eq!(done.blobs, 3 * 2 + 1, "{done:?}");
    assert!(done.after.bytes <= limit, "{done:?} limit {limit}");
    assert_eq!(done.after.records, 3);
    assert_eq!(done.temporary, 1);
    assert!(tmp.join("new").exists());
    assert!(!tmp.join("old").exists());
    // The kept ones are the three most recently used: 0 (just hit), 5 and 4.
    let kept: Vec<bool> = keys.iter().map(|(key, _)| hit(&store, key)).collect();
    assert_eq!(kept, [true, false, false, false, true, true]);
    for (key, result) in [&keys[0], &keys[4], &keys[5]] {
        for digest in blobs_named(result) {
            assert!(store.verify_blob(&digest).is_ok(), "{key:?}");
        }
    }
    for (_, result) in [&keys[1], &keys[2], &keys[3]] {
        for file in &result.output_files {
            let digest = file.digest.clone().ok_or("no digest")?;
            assert!(!store.has_blob(&digest));
        }
    }
    assert!(!store.has_blob(&orphan));
    Ok(())
}

#[test]
fn a_blob_two_records_reach_stays_while_one_of_them_is_kept() -> Test {
    let scratch = Scratch::new("shared")?;
    let store = store_in(&scratch.0)?;
    let shared = store.put_bytes(&vec![b's'; 3000])?;
    let old = record(&store, 1, 100, Some(&shared))?;
    let new = record(&store, 2, 100, Some(&shared))?;
    age(&store, &old.0, 500)?;
    age(&store, &new.0, 5)?;
    // Room for the new record and what it reaches, the shared blob included, not for the old: what
    // a store that holds only the new record takes.
    let alone = Scratch::new("alone")?;
    let other = store_in(&alone.0)?;
    let other_shared = other.put_bytes(&vec![b's'; 3000])?;
    record(&other, 2, 100, Some(&other_shared))?;
    let one = other.usage()?.bytes + 20;
    let done = collect(&store, one)?;
    assert_eq!(done.records, 1, "{done:?} limit {one}");
    assert!(hit(&store, &new.0));
    assert!(!hit(&store, &old.0));
    assert!(store.verify_blob(&shared).is_ok());
    // Only the shared blob is left of the old record's reach once the new one goes too.
    let done = collect(&store, 0)?;
    assert_eq!(done.records, 1);
    assert!(!store.has_blob(&shared));
    Ok(())
}

#[test]
fn zero_empties_the_store_and_touches_nothing_else() -> Test {
    let scratch = Scratch::new("zero")?;
    let store = store_in(&scratch.0)?;
    for seed in 0..4 {
        record(&store, seed, 500, None)?;
    }
    let releases = store.root().join("releases");
    fs::create_dir_all(&releases)?;
    fs::write(releases.join("tool.json"), "{}")?;
    fs::write(scratch.0.join("neighbour"), "mine")?;
    fs::write(scratch.0.join("config.toml"), "[cache]\nenabled = true\n")?;
    let lock = store.lock_shared(Duration::from_secs(1))?;
    drop(lock);
    // The `last/` entries of the records that go, one that holds garbage, and the counters.
    let first = Sum::of(b"preimage of 0");
    store.write_last(&Sum::of(b"task one"), &first)?;
    store.write_last(&Sum::of(b"task two"), &Sum::of(b"no such record"))?;
    fs::write(store.root().join("last").join("ab".repeat(32)), "x")?;
    let stats = store.root().join("stats");
    fs::create_dir_all(&stats)?;
    fs::write(stats.join("old.json"), "{}")?;
    fs::write(stats.join("new.json"), "{}")?;
    old_file(&stats.join("old.json"), 100 * 86_400)?;

    let done = collect(&store, 0)?;
    assert_eq!(done.records, 4);
    assert_eq!(done.after.records, 0);
    assert_eq!(done.after.blobs, 0);
    assert_eq!(done.after.bytes, 0);
    assert_eq!(done.last, 3, "{done:?}");
    assert_eq!(done.stats, 1);
    assert!(stats.join("new.json").exists());
    assert!(!stats.join("old.json").exists());
    assert_eq!(fs::read_to_string(releases.join("tool.json"))?, "{}");
    assert_eq!(fs::read_to_string(scratch.0.join("neighbour"))?, "mine");
    assert!(scratch.0.join("config.toml").exists());
    assert!(store.root().join(".locks/store.lock").exists());
    let mut left = Vec::new();
    files_under(&store.root().join("cas"), &mut left);
    files_under(&store.root().join("ac"), &mut left);
    assert!(left.is_empty(), "{left:?}");
    Ok(())
}

#[test]
fn a_store_under_its_limit_loses_only_what_nothing_reaches() -> Test {
    let scratch = Scratch::new("under")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = record(&store, 1, 200, None)?;
    let orphan = store.put_bytes(b"orphan")?;
    let done = collect(&store, 1 << 30)?;
    assert_eq!(done.records, 0);
    assert_eq!(done.blobs, 1);
    assert!(hit(&store, &key));
    for digest in blobs_named(&result) {
        assert!(store.verify_blob(&digest).is_ok());
    }
    assert!(!store.has_blob(&orphan));
    Ok(())
}

// ------------------------------------------------------------------------- what is not trusted

#[test]
fn a_corrupt_record_or_one_naming_a_missing_blob_is_removed() -> Test {
    let scratch = Scratch::new("corrupt")?;
    let store = store_in(&scratch.0)?;
    let good = record(&store, 1, 100, None)?;
    let garbage = record(&store, 2, 100, None)?;
    let missing = record(&store, 3, 100, None)?;
    fs::write(record_path(&store, &garbage.0), b"\xff\xff not a record")?;
    let own = missing
        .1
        .output_files
        .first()
        .and_then(|f| f.digest.clone())
        .ok_or("no digest")?;
    make_writable(&blob_path(&store, &own));
    fs::remove_file(blob_path(&store, &own))?;
    let done = collect(&store, 1 << 30)?;
    assert_eq!(done.records, 2, "{done:?}");
    assert!(hit(&store, &good.0));
    assert!(!record_path(&store, &garbage.0).exists());
    assert!(!record_path(&store, &missing.0).exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_in_the_store_is_never_followed_and_a_linked_directory_is_refused() -> Test {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new("links")?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("precious"), "keep")?;
    let store = store_in(&scratch.0.join("home"))?;
    record(&store, 1, 100, None)?;
    // A link where a blob should be, to a file outside; one where a bucket should be.
    let bucket = store.root().join("cas/sha256/ab");
    symlink(&outside, &bucket)?;
    symlink(
        outside.join("precious"),
        store.root().join("cas/sha256").join("cd"),
    )?;
    symlink(&outside, store.root().join("last").join("x"))
        .or_else(|_| fs::create_dir_all(store.root().join("last")).map(|()| ()))?;
    collect(&store, 0)?;
    assert_eq!(fs::read_to_string(outside.join("precious"))?, "keep");
    assert!(outside.exists());
    // A link where the directory of the records should be: refused, nothing outside is touched.
    let linked = Scratch::new("linked")?;
    let store = store_in(&linked.0)?;
    record(&store, 1, 100, None)?;
    fs::remove_dir_all(store.root().join("ac"))?;
    symlink(&outside, store.root().join("ac"))?;
    let lock = store.lock_exclusive(Duration::from_secs(1))?;
    let refused = store.gc(&lock, 0, SystemTime::now());
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(fs::read_to_string(outside.join("precious"))?, "keep");
    Ok(())
}

#[cfg(unix)]
#[test]
fn files_of_any_mode_are_removed_and_a_directory_that_cannot_be_written_is_reported() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("modes")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = record(&store, 1, 100, None)?;
    // Blobs are 0400, records 0600, directories 0700: all removed.
    let own = result
        .output_files
        .first()
        .and_then(|f| f.digest.clone())
        .ok_or("no digest")?;
    let mode = |path: &Path| -> Result<u32, Box<dyn Error>> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o777)
    };
    assert_eq!(mode(&blob_path(&store, &own))?, 0o400);
    assert_eq!(mode(&record_path(&store, &key))?, 0o600);
    fs::set_permissions(record_path(&store, &key), fs::Permissions::from_mode(0o400))?;
    let (key2, _) = record(&store, 2, 100, None)?;
    // A bucket that the owner cannot write: the record in it cannot be removed.
    let bucket = record_path(&store, &key2)
        .parent()
        .map(Path::to_owned)
        .ok_or("no parent")?;
    fs::set_permissions(&bucket, fs::Permissions::from_mode(0o500))?;
    let can_write = fs::write(bucket.join("probe"), "x").is_ok();
    if can_write {
        fs::remove_file(bucket.join("probe"))?;
        eprintln!("skipped the read-only directory: the user can write anywhere (root)");
        fs::set_permissions(&bucket, fs::Permissions::from_mode(0o700))?;
        let done = collect(&store, 0)?;
        assert_eq!(done.after.records, 0);
        return Ok(());
    }
    let done = collect(&store, 0)?;
    assert!(done.failed >= 1, "{done:?}");
    assert!(record_path(&store, &key2).exists());
    // The next collection, once the directory can be written, finishes the job.
    fs::set_permissions(&bucket, fs::Permissions::from_mode(0o700))?;
    let done = collect(&store, 0)?;
    assert_eq!(done.failed, 0);
    assert_eq!(done.after.records, 0);
    Ok(())
}

// ------------------------------------------------------------------------- the lock

#[test]
fn a_collection_needs_the_exclusive_lock_and_a_run_denies_it() -> Test {
    let scratch = Scratch::new("lock")?;
    let store = store_in(&scratch.0)?;
    record(&store, 1, 100, None)?;
    let run = store.lock_shared(Duration::from_secs(1))?;
    assert!(!run.is_exclusive());
    // Not the exclusive lock: refused, and nothing is removed.
    let refused = store.gc(&run, 0, SystemTime::now());
    assert!(refused.is_err());
    assert_eq!(store.usage()?.records, 1);
    // While a run holds it: no lock without waiting, and after the wait the code of the store.
    assert!(store.try_lock_exclusive()?.is_none());
    let started = Instant::now();
    let waited = store.lock_exclusive(Duration::from_millis(300));
    match waited {
        Err(problem) => assert_eq!(problem.code, codes::BUSY),
        Ok(_) => return Err("the exclusive lock was given to a run's store".into()),
    }
    assert!(started.elapsed() >= Duration::from_millis(250));
    drop(run);
    let free = store.try_lock_exclusive()?.ok_or("the lock is free")?;
    assert!(free.is_exclusive());
    // And while a collection holds it, a run waits.
    assert!(store.lock_shared(Duration::from_millis(200)).is_err());
    drop(free);
    assert!(store.lock_shared(Duration::from_millis(200)).is_ok());
    Ok(())
}

/// 200 rounds: a reader holds the shared lock and reads every blob of a record while a thread
/// asks for a collection that would remove all of it. The collection waits for the reader, so
/// what the reader reads is always whole.
#[test]
fn two_hundred_collections_started_during_a_restore_never_remove_what_it_reads() -> Test {
    let scratch = Scratch::new("rounds")?;
    let store = store_in(&scratch.0)?;
    let mut removed_between = 0;
    for round in 0..200_u32 {
        let (key, result) = record(&store, round % 3, 2000, None)?;
        let reading = Arc::new(Barrier::new(2));
        let collector = {
            let (store, reading) = (store.clone(), Arc::clone(&reading));
            std::thread::spawn(move || -> Result<(), String> {
                reading.wait();
                // Started while the reader holds the lock: it waits for it.
                let lock = store
                    .lock_exclusive(Duration::from_secs(10))
                    .map_err(|p| p.to_string())?;
                store
                    .gc(&lock, 0, SystemTime::now())
                    .map(|_| ())
                    .map_err(|p| p.to_string())
            })
        };
        let lock = store.lock_shared(Duration::from_secs(10))?;
        reading.wait();
        // Give the collector the time to ask, then read through the whole record.
        std::thread::sleep(Duration::from_millis(1));
        assert!(hit(&store, &key), "round {round}: the record went");
        for digest in blobs_named(&result) {
            store
                .verify_blob(&digest)
                .map_err(|e| format!("round {round}: {e}"))?;
        }
        drop(lock);
        collector.join().map_err(|_| "the collector panicked")??;
        if !hit(&store, &key) {
            removed_between += 1;
        }
    }
    // Once the reader let go, the collection did its work: the store is empty each time.
    assert_eq!(removed_between, 200);
    assert_eq!(store.usage()?.records, 0);
    Ok(())
}

// ------------------------------------------------------------------------- a collection that is killed

static HELD: AtomicBool = AtomicBool::new(false);

/// In a child: at the stage `CACHE_HOOK` names, the `CACHE_AFTER`th time, writes the signal file
/// and waits to be killed.
fn child_hook(stage: Stage) -> Result<(), String> {
    if std::env::var("CACHE_HOOK").ok() != Some(format!("{stage:?}")) {
        return Ok(());
    }
    static SEEN: AtomicU32 = AtomicU32::new(0);
    let after: u32 = std::env::var("CACHE_AFTER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    if SEEN.fetch_add(1, Ordering::SeqCst) + 1 < after || HELD.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    if let Ok(signal) = std::env::var("CACHE_SIGNAL") {
        fs::write(signal, "reached").ok();
    }
    std::thread::sleep(Duration::from_secs(600));
    Ok(())
}

/// The body of the `child` test: a collection that stops at a stage. Nothing unless started by
/// [`spawn`].
#[test]
fn child() -> Test {
    let Ok(home) = std::env::var("CACHE_HOME") else {
        return Ok(());
    };
    let store = Store::new(
        Path::new(&home),
        Options {
            test_hook: Some(child_hook),
        },
    )?;
    let lock = store.lock_exclusive(Duration::from_secs(30))?;
    store.gc(&lock, 0, SystemTime::now())?;
    Ok(())
}

fn spawn(home: &Path, stage: Stage, after: u32, signal: &Path) -> Result<Child, Box<dyn Error>> {
    Ok(Command::new(std::env::current_exe()?)
        .args(["child", "--exact", "--nocapture", "--test-threads", "1"])
        .env("CACHE_HOME", home)
        .env("CACHE_HOOK", format!("{stage:?}"))
        .env("CACHE_AFTER", after.to_string())
        .env("CACHE_SIGNAL", signal)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?)
}

#[test]
fn a_collection_killed_after_any_step_leaves_no_record_naming_a_missing_blob() -> Test {
    let mut killed = 0;
    for round in 0..40_u32 {
        let scratch = Scratch::new("killed")?;
        let store = store_in(&scratch.0)?;
        let mut keys = Vec::new();
        for seed in 0..5 {
            keys.push(record(&store, seed, 300, None)?);
        }
        store.put_bytes(b"an orphan")?;
        let (stage, after) = if round % 2 == 0 {
            (Stage::GcRecordRemoved, 1 + round / 2 % 5)
        } else {
            (Stage::GcBlobRemoved, 1 + round / 2 % 12)
        };
        let signal = scratch.0.join("signal");
        let mut child = spawn(&scratch.0, stage, after, &signal)?;
        let start = Instant::now();
        while !signal.exists() && child.try_wait()?.is_none() {
            if start.elapsed() > Duration::from_secs(60) {
                child.kill()?;
                return Err("the child never reached its stage".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if signal.exists() {
            child.kill()?;
            killed += 1;
        }
        child.wait()?;
        // Whatever was done: a record that is left names blobs that are all there.
        for (key, result) in &keys {
            if record_path(&store, key).exists() {
                for digest in blobs_named(result) {
                    assert!(store.verify_blob(&digest).is_ok(), "round {round}");
                }
                assert!(hit(&store, key), "round {round}");
            }
        }
        // The lock is free again (the system released it), and the next collection finishes.
        let done = collect(&store, 0)?;
        assert_eq!(done.after, Default::default(), "round {round}");
        let mut left = Vec::new();
        files_under(&store.root().join("cas"), &mut left);
        files_under(&store.root().join("ac"), &mut left);
        assert!(left.is_empty(), "{left:?}");
        assert!(is_hex_digest(&keys[0].0.hex()));
    }
    assert!(killed >= 30, "only {killed} of 40 children were killed");
    Ok(())
}
