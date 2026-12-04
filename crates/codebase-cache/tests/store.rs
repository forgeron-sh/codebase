//! Milestone J1 of MIS-0055 (DEC-0061): the local store writes atomically and reads verified.
//!
//! - a record and its blobs round-trip; a blob that exists is kept;
//! - a record is never visible before its blobs: the test hook holds a child process after each
//!   stage of a write and the parent reads the store meanwhile;
//! - 200 child processes killed (`kill -9` on Unix, the process ended on Windows) at a stage of
//!   a store leave only temporary names and orphan blobs, never a record naming a missing blob,
//!   and never a blob under a name that is not the digest of its bytes (the store is walked);
//! - a flipped byte, a removed or a truncated blob, a truncated record: the next read is a miss,
//!   the record (and the bad blob) are removed, and the problem carries its code;
//! - no path is built from anything but digests and fixed names: a planted link at
//!   `cache/ac/sha256/<2>` (or anywhere the store writes) makes the write fail, and nothing is
//!   written through it;
//! - the store lock is shared, the hook can fail a write as a full disk would.

use std::cell::Cell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use codebase_cache::key::Sum;
use codebase_cache::record::{ActionResult, Digest, OutputFile};
use codebase_cache::store::{
    BlobError, Found, LogSegments, Options, Stage, Store, blobs_named, codes, is_hex_digest,
    log_segments_of, preimage_of, set_log_segments, set_preimage,
};
use prost::Message;

type Test = Result<(), Box<dyn Error>>;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A scratch directory, removed at the end.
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
        make_writable(&self.0);
        fs::remove_dir_all(&self.0).ok();
    }
}

/// Gives the write permission back to everything under `path`, so that a test that took it away
/// can clean up.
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
    {
        let _ = path;
    }
}

fn store_in(dir: &Path) -> Result<Store, Box<dyn Error>> {
    Ok(Store::new(dir, Options::default())?)
}

/// A record for `seed`: three blobs, a preimage whose SHA-256 is the key, two logs.
fn sample(store: &Store, seed: u32) -> Result<(Sum, ActionResult), Box<dyn Error>> {
    let preimage = format!("preimage of {seed}").into_bytes();
    let key = Sum::of(&preimage);
    let preimage_digest = store.put_bytes(&preimage)?;
    let main = store.put_bytes(format!("main {seed}\n").as_bytes())?;
    let other = store.put_bytes(&vec![b'x'; 100_000 + seed as usize])?;
    let stdout = store.put_bytes(b"hello\n")?;
    let mut result = ActionResult {
        output_files: vec![
            OutputFile {
                path: "dist/main.js".to_owned(),
                digest: Some(main),
                is_executable: false,
                contents: Vec::new(),
                node_properties: None,
            },
            OutputFile {
                path: "dist/big.bin".to_owned(),
                digest: Some(other),
                is_executable: true,
                contents: Vec::new(),
                node_properties: None,
            },
        ],
        stdout_digest: Some(stdout),
        ..ActionResult::default()
    };
    set_preimage(&mut result, &preimage_digest);
    Ok((key, result))
}

fn blob_file(store: &Store, digest: &Digest) -> PathBuf {
    store
        .root()
        .join("cas")
        .join("sha256")
        .join(digest.hash.get(..2).unwrap_or("00"))
        .join(&digest.hash)
}

fn record_file(store: &Store, key: &Sum) -> PathBuf {
    let hex = key.hex();
    store
        .root()
        .join("ac")
        .join("sha256")
        .join(hex.get(..2).unwrap_or("00"))
        .join(hex)
}

// ---------------------------------------------------------------------------------------------
// Round trip
// ---------------------------------------------------------------------------------------------

#[test]
fn a_record_and_its_blobs_round_trip() -> Test {
    let scratch = Scratch::new("roundtrip")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 1)?;
    assert_eq!(store.find(&key), Found::Miss);
    store.put_record(&key, &result)?;
    match store.find(&key) {
        Found::Hit(found) => assert_eq!(*found, result),
        other @ (Found::Miss | Found::Bad(_)) => return Err(format!("not a hit: {other:?}").into()),
    }
    for digest in blobs_named(&result) {
        let mut copy = Vec::new();
        store.copy_to(&digest, &mut copy)?;
        assert_eq!(Digest::of(&copy), digest);
        assert!(store.has_blob(&digest));
    }
    // The preimage is the one of the key.
    let preimage = preimage_of(&result).ok_or("no preimage")?;
    assert_eq!(Sum::of(&store.read_bytes(&preimage, 1 << 20)?), key);
    Ok(())
}

#[test]
fn the_layout_is_the_one_of_dec_0061() -> Test {
    let scratch = Scratch::new("layout")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 2)?;
    store.put_record(&key, &result)?;
    assert_eq!(store.root(), scratch.0.join("cache"));
    for digest in blobs_named(&result) {
        let path = blob_file(&store, &digest);
        assert!(path.is_file(), "{}", path.display());
        // Read-only once named.
        assert!(
            fs::metadata(&path)?.permissions().readonly(),
            "{}",
            path.display()
        );
    }
    assert!(record_file(&store, &key).is_file());
    // Nothing is left under tmp/.
    assert_eq!(fs::read_dir(store.root().join("tmp"))?.count(), 0);
    Ok(())
}

#[test]
fn a_blob_that_exists_is_kept() -> Test {
    let scratch = Scratch::new("kept")?;
    let store = store_in(&scratch.0)?;
    let first = store.put_bytes(b"same bytes")?;
    let path = blob_file(&store, &first);
    let before = fs::metadata(&path)?;
    std::thread::sleep(Duration::from_millis(20));
    let second = store.put_bytes(b"same bytes")?;
    assert_eq!(first, second);
    let after = fs::metadata(&path)?;
    assert_eq!(before.modified()?, after.modified()?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(before.ino(), after.ino(), "the existing file was replaced");
    }
    assert_eq!(fs::read_dir(store.root().join("tmp"))?.count(), 0);
    Ok(())
}

#[test]
fn put_reader_hashes_while_it_writes_and_obeys_its_limit() -> Test {
    let scratch = Scratch::new("reader")?;
    let store = store_in(&scratch.0)?;
    let bytes = vec![7_u8; 300_000];
    let digest = store.put_reader(&mut bytes.as_slice(), 300_000)?;
    assert_eq!(digest, Digest::of(&bytes));
    let over = store.put_reader(&mut bytes.as_slice(), 299_999);
    assert_eq!(over.map_err(|p| p.code), Err(codes::LIMITS));
    // The refused one left nothing: no temporary name, no blob.
    assert_eq!(fs::read_dir(store.root().join("tmp"))?.count(), 0);
    let empty = store.put_bytes(b"")?;
    assert_eq!(empty, Digest::of(b""));
    Ok(())
}

#[test]
fn the_preimage_and_the_log_segments_are_named_in_the_record() -> Test {
    let mut result = ActionResult::default();
    let digest = Digest::of(b"preimage");
    set_preimage(&mut result, &digest);
    set_preimage(&mut result, &digest);
    assert_eq!(preimage_of(&result), Some(digest));
    let segments = LogSegments {
        stdout: vec![3, 9],
        stderr: vec![],
    };
    set_log_segments(&mut result, &segments);
    assert_eq!(log_segments_of(&result), Some(segments));
    // The record still round-trips as a REAPI ActionResult.
    let bytes = result.encode_to_vec();
    assert_eq!(ActionResult::decode(bytes.as_slice())?, result);
    assert!(is_hex_digest(&Sum::of(b"x").hex()));
    assert!(!is_hex_digest("../../etc/passwd"));
    assert!(!is_hex_digest(&"A".repeat(64)));
    Ok(())
}

#[test]
fn a_relative_home_is_refused() {
    let refused = Store::new(Path::new("relative/home"), Options::default());
    assert_eq!(refused.err().map(|p| p.code), Some(codes::UNUSABLE));
}

#[test]
fn a_record_is_never_written_before_the_blobs_it_names() -> Test {
    let scratch = Scratch::new("missing-blob")?;
    let store = store_in(&scratch.0)?;
    let (key, mut result) = sample(&store, 3)?;
    result.output_files.push(OutputFile {
        path: "gone".to_owned(),
        digest: Some(Digest::of(b"never stored")),
        is_executable: false,
        contents: Vec::new(),
        node_properties: None,
    });
    let refused = store.put_record(&key, &result);
    assert_eq!(refused.map_err(|p| p.code), Err(codes::UNUSABLE));
    assert!(!record_file(&store, &key).exists());
    assert_eq!(store.find(&key), Found::Miss);
    Ok(())
}

#[test]
fn a_digest_that_is_no_digest_names_no_path() -> Test {
    let scratch = Scratch::new("badname")?;
    let store = store_in(&scratch.0)?;
    let (key, mut result) = sample(&store, 4)?;
    let evil = Digest {
        hash: "../../../../escape".to_owned(),
        size_bytes: 3,
    };
    assert!(!store.has_blob(&evil));
    assert!(matches!(
        store.copy_to(&evil, &mut Vec::new()),
        Err(BlobError::Corrupt(_))
    ));
    result.output_files.push(OutputFile {
        path: "x".to_owned(),
        digest: Some(evil.clone()),
        is_executable: false,
        contents: Vec::new(),
        node_properties: None,
    });
    assert!(store.put_record(&key, &result).is_err());
    // The same record written by hand, behind the store's back: refused when read, removed.
    let path = record_file(&store, &key);
    fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    fs::write(&path, result.encode_to_vec())?;
    match store.find(&key) {
        Found::Bad(problem) => assert_eq!(problem.code, codes::CORRUPT),
        other @ (Found::Miss | Found::Hit(_)) => {
            return Err(format!("not refused: {other:?}").into());
        }
    }
    assert!(!path.exists());
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Corruption
// ---------------------------------------------------------------------------------------------

fn flip_a_byte(path: &Path) -> Test {
    make_writable(path);
    let mut bytes = fs::read(path)?;
    let middle = bytes.len() / 2;
    let byte = bytes.get_mut(middle).ok_or("empty file")?;
    *byte ^= 0x01;
    fs::write(path, bytes)?;
    Ok(())
}

#[test]
fn a_flipped_byte_in_a_blob_is_found_on_the_copy_and_removes_the_record_and_the_blob() -> Test {
    let scratch = Scratch::new("flip")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 5)?;
    store.put_record(&key, &result)?;
    let digest = result
        .output_files
        .first()
        .and_then(|f| f.digest.clone())
        .ok_or("no file")?;
    flip_a_byte(&blob_file(&store, &digest))?;
    // The size is right, so the record is found; the copy says what is wrong.
    assert!(matches!(store.find(&key), Found::Hit(_)));
    let mut out = Vec::new();
    match store.copy_to(&digest, &mut out) {
        Err(BlobError::Corrupt(_)) => {}
        other => return Err(format!("not corrupt: {other:?}").into()),
    }
    store.discard(&key, Some(&digest));
    assert_eq!(store.find(&key), Found::Miss);
    assert!(!blob_file(&store, &digest).exists());
    assert!(!record_file(&store, &key).exists());
    // The other blobs of the record stay: they are good, and another record may name them.
    let other = result
        .output_files
        .get(1)
        .and_then(|f| f.digest.clone())
        .ok_or("no second file")?;
    assert!(blob_file(&store, &other).exists());
    Ok(())
}

#[test]
fn a_removed_blob_turns_the_next_read_into_a_miss_with_its_code() -> Test {
    let scratch = Scratch::new("removed")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 6)?;
    store.put_record(&key, &result)?;
    let digest = result.stdout_digest.clone().ok_or("no stdout")?;
    let path = blob_file(&store, &digest);
    make_writable(&path);
    fs::remove_file(&path)?;
    match store.find(&key) {
        Found::Bad(problem) => {
            assert_eq!(problem.code, codes::CORRUPT);
            assert!(problem.what.contains("missing"), "{}", problem.what);
        }
        other @ (Found::Miss | Found::Hit(_)) => {
            return Err(format!("not bad: {other:?}").into());
        }
    }
    assert!(!record_file(&store, &key).exists(), "the record was kept");
    assert_eq!(store.find(&key), Found::Miss);
    Ok(())
}

#[test]
fn a_truncated_blob_is_not_a_blob() -> Test {
    let scratch = Scratch::new("truncated-blob")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 7)?;
    store.put_record(&key, &result)?;
    let digest = result
        .output_files
        .get(1)
        .and_then(|f| f.digest.clone())
        .ok_or("no second file")?;
    let path = blob_file(&store, &digest);
    make_writable(&path);
    let bytes = fs::read(&path)?;
    fs::write(&path, bytes.get(..bytes.len() / 2).unwrap_or_default())?;
    assert!(matches!(store.find(&key), Found::Bad(_)));
    assert_eq!(store.find(&key), Found::Miss);
    // Writing the same blob again heals the name.
    let again = store.put_bytes(&vec![b'x'; 100_000 + 7])?;
    assert_eq!(again, digest);
    assert!(store.has_blob(&digest));
    Ok(())
}

#[test]
fn a_flipped_byte_in_the_preimage_is_a_bad_record() -> Test {
    let scratch = Scratch::new("preimage")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 8)?;
    store.put_record(&key, &result)?;
    let preimage = preimage_of(&result).ok_or("no preimage")?;
    flip_a_byte(&blob_file(&store, &preimage))?;
    match store.find(&key) {
        Found::Bad(problem) => assert_eq!(problem.code, codes::CORRUPT),
        other @ (Found::Miss | Found::Hit(_)) => {
            return Err(format!("not bad: {other:?}").into());
        }
    }
    assert_eq!(store.find(&key), Found::Miss);
    Ok(())
}

#[test]
fn a_truncated_or_garbled_record_is_removed() -> Test {
    let scratch = Scratch::new("record")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 9)?;
    store.put_record(&key, &result)?;
    let path = record_file(&store, &key);
    let bytes = fs::read(&path)?;
    fs::write(&path, bytes.get(..bytes.len() / 2).unwrap_or_default())?;
    assert!(matches!(store.find(&key), Found::Bad(_)));
    assert!(!path.exists());
    fs::write(&path, [0xff_u8; 64])?;
    assert!(matches!(store.find(&key), Found::Bad(_)));
    assert!(!path.exists());
    // A record that is not even a file.
    fs::create_dir_all(&path)?;
    assert!(matches!(store.find(&key), Found::Miss | Found::Bad(_)));
    Ok(())
}

#[test]
fn a_record_of_another_key_is_not_this_keys_record() -> Test {
    let scratch = Scratch::new("swapped")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 10)?;
    let (other_key, _) = sample(&store, 11)?;
    store.put_record(&key, &result)?;
    // Copied under the name of another key: its preimage is not that key's.
    let to = record_file(&store, &other_key);
    fs::create_dir_all(to.parent().ok_or("no parent")?)?;
    fs::copy(record_file(&store, &key), &to)?;
    assert!(matches!(store.find(&other_key), Found::Bad(_)));
    assert!(!to.exists());
    assert!(matches!(store.find(&key), Found::Hit(_)));
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Paths and permissions
// ---------------------------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn a_link_where_the_store_writes_is_never_written_through() -> Test {
    use std::os::unix::fs::symlink;
    for plant in ["ac", "cas", "tmp", "last", ".locks"] {
        let scratch = Scratch::new(&format!("link-{}", plant.trim_start_matches('.')))?;
        let elsewhere = scratch.0.join("elsewhere");
        fs::create_dir_all(&elsewhere)?;
        let store = store_in(&scratch.0.join("home"))?;
        fs::create_dir_all(store.root())?;
        symlink(&elsewhere, store.root().join(plant))?;
        let (key, _) = (Sum::of(b"k"), ());
        let result = (|| -> Result<(), codebase_cache::store::Problem> {
            let digest = store.put_bytes(b"blob")?;
            let mut record = ActionResult {
                stdout_digest: Some(digest),
                ..ActionResult::default()
            };
            let preimage = store.put_bytes(b"k")?;
            set_preimage(&mut record, &preimage);
            store.put_record(&key, &record)?;
            store.write_last(&key, &key)?;
            store.lock_shared(Duration::from_millis(10)).map(|_| ())
        })();
        let problem = result
            .err()
            .ok_or(format!("a link at {plant} was accepted"))?;
        assert_eq!(problem.code, codes::UNUSABLE, "{plant}: {problem}");
        assert_eq!(
            fs::read_dir(&elsewhere)?.count(),
            0,
            "something was written through the link at {plant}"
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_at_ac_sha256_two_fails_the_record_without_writing_through_it() -> Test {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new("link-two")?;
    let elsewhere = scratch.0.join("elsewhere");
    fs::create_dir_all(&elsewhere)?;
    let store = store_in(&scratch.0.join("home"))?;
    let (key, result) = sample(&store, 12)?;
    let hex = key.hex();
    let two = store
        .root()
        .join("ac")
        .join("sha256")
        .join(hex.get(..2).unwrap_or("00"));
    fs::create_dir_all(two.parent().ok_or("no parent")?)?;
    symlink(&elsewhere, &two)?;
    let refused = store.put_record(&key, &result);
    assert_eq!(refused.map_err(|p| p.code), Err(codes::UNUSABLE));
    assert_eq!(fs::read_dir(&elsewhere)?.count(), 0);
    assert!(fs::symlink_metadata(&two)?.file_type().is_symlink());
    // A blob whose first two digits name a planted link is refused the same way.
    let digest = Digest::of(b"planted");
    let blob_two = store
        .root()
        .join("cas")
        .join("sha256")
        .join(digest.hash.get(..2).unwrap_or("00"));
    fs::create_dir_all(blob_two.parent().ok_or("no parent")?)?;
    symlink(&elsewhere, &blob_two)?;
    assert_eq!(
        store.put_bytes(b"planted").map_err(|p| p.code),
        Err(codes::UNUSABLE)
    );
    assert_eq!(fs::read_dir(&elsewhere)?.count(), 0);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_record_or_a_blob_is_never_read_through() -> Test {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new("link-read")?;
    let store = store_in(&scratch.0.join("home"))?;
    let (key, result) = sample(&store, 13)?;
    store.put_record(&key, &result)?;
    // A blob replaced by a link to a file that holds the same bytes: not a regular file.
    let digest = result.stdout_digest.clone().ok_or("no stdout")?;
    let path = blob_file(&store, &digest);
    let copy = scratch.0.join("copy");
    fs::write(&copy, b"hello\n")?;
    make_writable(&path);
    fs::remove_file(&path)?;
    symlink(&copy, &path)?;
    assert!(!store.has_blob(&digest));
    assert!(matches!(
        store.copy_to(&digest, &mut Vec::new()),
        Err(BlobError::Corrupt(_))
    ));
    // The same for the record.
    let record = record_file(&store, &key);
    let kept = scratch.0.join("kept-record");
    fs::copy(&record, &kept)?;
    fs::remove_file(&record)?;
    symlink(&kept, &record)?;
    assert!(matches!(store.find(&key), Found::Bad(_)));
    assert!(kept.exists(), "the file behind the link is not removed");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_store_that_cannot_be_written_says_so_with_its_code() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("readonly")?;
    let home = scratch.0.join("home");
    let store = store_in(&home)?;
    store.put_bytes(b"first")?;
    fs::set_permissions(store.root(), fs::Permissions::from_mode(0o555))?;
    fs::set_permissions(store.root().join("tmp"), fs::Permissions::from_mode(0o555))?;
    // The superuser writes anyway: then there is nothing to check.
    let root_user = fs::File::create(store.root().join("tmp").join("probe")).is_ok();
    if root_user {
        eprintln!("skipped: the permissions do not bind this user");
        return Ok(());
    }
    let refused = store.put_bytes(b"second");
    assert_eq!(refused.map_err(|p| p.code), Err(codes::UNUSABLE));
    // Reading what is there still works.
    assert!(store.has_blob(&Digest::of(b"first")));
    Ok(())
}

#[test]
fn the_lock_is_shared_and_keeps_an_exclusive_one_out() -> Test {
    let scratch = Scratch::new("lock")?;
    let store = store_in(&scratch.0)?;
    let first = store.lock_shared(Duration::from_secs(1))?;
    let second = store.lock_shared(Duration::from_secs(1))?;
    let path = store.root().join(".locks").join("store.lock");
    let other = fs::OpenOptions::new().write(true).open(&path)?;
    assert!(matches!(
        other.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    drop(first);
    assert!(matches!(
        other.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    drop(second);
    other.try_lock()?;
    // A collection holds it: a run waits at most its wait, then says so.
    let started = Instant::now();
    let refused = store.lock_shared(Duration::from_millis(150));
    assert_eq!(refused.err().map(|p| p.code), Some(codes::UNUSABLE));
    assert!(started.elapsed() >= Duration::from_millis(100));
    drop(other);
    store.lock_shared(Duration::from_secs(1))?;
    Ok(())
}

#[test]
fn a_hit_sets_the_last_use_of_the_record() -> Test {
    let scratch = Scratch::new("touch")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 14)?;
    store.put_record(&key, &result)?;
    let path = record_file(&store, &key);
    let long_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::OpenOptions::new()
        .write(true)
        .open(&path)?
        .set_modified(long_ago)?;
    store.touch(&key);
    let modified = fs::metadata(&path)?.modified()?;
    assert!(
        modified > SystemTime::now() - Duration::from_secs(60),
        "the modification time was not set"
    );
    Ok(())
}

#[test]
fn the_key_of_the_last_record_of_a_task_is_kept() -> Test {
    let scratch = Scratch::new("last")?;
    let store = store_in(&scratch.0)?;
    let name = Sum::of(b"worktree and task");
    let key = Sum::of(b"a key");
    assert_eq!(store.read_last(&name), None);
    store.write_last(&name, &key)?;
    assert_eq!(store.read_last(&name), Some(key));
    let newer = Sum::of(b"a newer key");
    store.write_last(&name, &newer)?;
    assert_eq!(store.read_last(&name), Some(newer));
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The hook: a full disk
// ---------------------------------------------------------------------------------------------

thread_local! {
    static FAIL_AT: Cell<Option<Stage>> = const { Cell::new(None) };
}

fn fail_at_stage(stage: Stage) -> Result<(), String> {
    if FAIL_AT.with(Cell::get) == Some(stage) {
        return Err("no space left on device".to_owned());
    }
    Ok(())
}

#[test]
fn a_write_that_fails_leaves_no_name_and_no_temporary_file() -> Test {
    for stage in [Stage::BlobSynced, Stage::RecordSynced] {
        let scratch = Scratch::new("full")?;
        let store = Store::new(
            &scratch.0,
            Options {
                test_hook: Some(fail_at_stage),
            },
        )?;
        FAIL_AT.with(|fail| fail.set(Some(stage)));
        let outcome = (|| -> Result<(), codebase_cache::store::Problem> {
            let (key, result) = {
                let preimage = b"p".to_vec();
                let digest = store.put_bytes(&preimage)?;
                let mut result = ActionResult::default();
                set_preimage(&mut result, &digest);
                (Sum::of(&preimage), result)
            };
            store.put_record(&key, &result)
        })();
        FAIL_AT.with(|fail| fail.set(None));
        let problem = outcome.err().ok_or("the write did not fail")?;
        assert_eq!(problem.code, codes::UNUSABLE);
        assert!(problem.what.contains("no space left"), "{}", problem.what);
        assert_eq!(
            fs::read_dir(store.root().join("tmp"))?.count(),
            0,
            "a temporary file stayed at {stage:?}"
        );
        let mut named = 0;
        walk(store.root(), &mut |path| {
            if path.starts_with(store.root().join("cas"))
                || path.starts_with(store.root().join("ac"))
            {
                named += 1;
            }
        })?;
        if stage == Stage::BlobSynced {
            assert_eq!(named, 0, "something was named at {stage:?}");
        }
    }
    Ok(())
}

fn walk(dir: &Path, each: &mut dyn FnMut(&Path)) -> Test {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if fs::symlink_metadata(&path)?.is_dir() {
            walk(&path, each)?;
        } else {
            each(&path);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Child processes: a record is never visible before its blobs; kill -9 leaves a sound store
// ---------------------------------------------------------------------------------------------

/// The exit status of a child that stopped as a crash would.
const CRASH_STATUS: i32 = 70;

static HELD: AtomicBool = AtomicBool::new(false);

/// The hook of a child: at the stage named by `CACHE_HOOK`, the first time, it writes the signal
/// file, then holds for `hold:<ms>` or exits without any cleanup.
fn child_hook(stage: Stage) -> Result<(), String> {
    if std::env::var("CACHE_HOOK").ok() != Some(format!("{stage:?}")) {
        return Ok(());
    }
    if HELD.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    if let Ok(signal) = std::env::var("CACHE_SIGNAL") {
        fs::write(signal, "reached").ok();
    }
    let action = std::env::var("CACHE_ACTION").unwrap_or_default();
    if action == "exit" {
        std::process::exit(CRASH_STATUS);
    }
    if let Some(ms) = action.strip_prefix("hold:").and_then(|ms| ms.parse().ok()) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    Ok(())
}

/// The body of the `child` test: nothing unless the test binary was started by [`spawn`].
#[test]
fn child() -> Test {
    let Ok(home) = std::env::var("CACHE_HOME") else {
        return Ok(());
    };
    let seed: u32 = std::env::var("CACHE_SEED")?.parse()?;
    let store = Store::new(
        Path::new(&home),
        Options {
            test_hook: Some(child_hook),
        },
    )?;
    let (key, result) = sample(&store, seed)?;
    store.put_record(&key, &result)?;
    println!("\nDONE={}", key.hex());
    Ok(())
}

fn spawn(
    home: &Path,
    seed: u32,
    stage: Stage,
    action: &str,
    signal: &Path,
) -> Result<Child, Box<dyn Error>> {
    Ok(Command::new(std::env::current_exe()?)
        .args(["child", "--exact", "--nocapture", "--test-threads", "1"])
        .env("CACHE_HOME", home)
        .env("CACHE_SEED", seed.to_string())
        .env("CACHE_HOOK", format!("{stage:?}"))
        .env("CACHE_ACTION", action)
        .env("CACHE_SIGNAL", signal)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?)
}

/// Waits until the child reached its stage (its signal file exists). False when it ended on
/// its own without reaching it: a blob it wanted to name was named already, so it had no
/// `BlobRenamed` to stop at.
fn wait_for(path: &Path, child: &mut Child) -> Result<bool, Box<dyn Error>> {
    let start = Instant::now();
    while !path.exists() {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(false);
            }
            return Err(format!("the child ended ({status}) before its stage").into());
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(true)
}

/// Every record of the store names blobs that exist, and every named blob holds the bytes its
/// name says: what a crash may leave is temporary names and blobs no record names.
fn assert_sound(store: &Store) -> Test {
    let ac = store.root().join("ac");
    let mut records = Vec::new();
    if ac.exists() {
        walk(&ac, &mut |path| records.push(path.to_owned()))?;
    }
    for path in records {
        let key = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(Sum::from_hex)
            .ok_or_else(|| format!("{} is not named by a key", path.display()))?;
        let result = ActionResult::decode(fs::read(&path)?.as_slice())?;
        for digest in blobs_named(&result) {
            assert!(
                store.has_blob(&digest),
                "the record {} names a missing blob {}",
                key.hex(),
                digest.hash
            );
        }
        assert!(matches!(store.find(&key), Found::Hit(_)), "{}", key.hex());
    }
    let cas = store.root().join("cas");
    if cas.exists() {
        walk(&cas, &mut |path| {
            let bytes = fs::read(path).unwrap_or_default();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            assert_eq!(
                Sum::of(&bytes).hex(),
                name,
                "{} is not the blob its name says",
                path.display()
            );
        })?;
    }
    Ok(())
}

#[test]
fn a_record_is_never_visible_before_its_blobs() -> Test {
    for stage in [
        Stage::BlobSynced,
        Stage::BlobRenamed,
        Stage::RecordSynced,
        Stage::RecordRenamed,
    ] {
        let scratch = Scratch::new("held")?;
        let home = scratch.0.join("home");
        let signal = scratch.0.join("signal");
        let seed = 100;
        let preimage = format!("preimage of {seed}").into_bytes();
        let key = Sum::of(&preimage);
        let mut child = spawn(&home, seed, stage, "hold:30000", &signal)?;
        assert!(wait_for(&signal, &mut child)?, "{stage:?} was not reached");
        let store = store_in(&home)?;
        let found = store.find(&key);
        match stage {
            Stage::BlobSynced | Stage::BlobRenamed | Stage::RecordSynced => {
                assert_eq!(found, Found::Miss, "a record was seen at {stage:?}");
                assert!(!record_file(&store, &key).exists());
            }
            Stage::RecordRenamed => {
                assert!(
                    matches!(found, Found::Hit(_)),
                    "no record at {stage:?}: {found:?}"
                );
            }
            // The stages of a collection are not among `Stage::ALL` (tests/gc.rs).
            Stage::GcRecordRemoved | Stage::GcBlobRemoved => {}
        }
        assert_sound(&store)?;
        child.kill()?;
        child.wait()?;
    }
    Ok(())
}

#[test]
fn a_child_that_exits_at_a_stage_leaves_a_sound_store() -> Test {
    for stage in Stage::ALL {
        let scratch = Scratch::new("exit")?;
        let home = scratch.0.join("home");
        let signal = scratch.0.join("signal");
        let child = spawn(&home, 7, stage, "exit", &signal)?;
        let output = child.wait_with_output()?;
        assert_eq!(output.status.code(), Some(CRASH_STATUS), "{stage:?}");
        assert_sound(&store_in(&home)?)?;
    }
    Ok(())
}

#[test]
fn two_hundred_children_killed_at_a_stage_leave_a_sound_store() -> Test {
    let scratch = Scratch::new("chaos")?;
    let home = scratch.0.join("home");
    let mut running: Vec<(Child, PathBuf)> = Vec::new();
    let mut killed = 0_usize;
    for index in 0_u32..200 {
        // A pseudo-random stage and a seed that repeats: several children write the same key.
        let stage = *Stage::ALL
            .get(((index.wrapping_mul(2_654_435_761) >> 7) % 4) as usize)
            .ok_or("no stage")?;
        // A child that stops after it named a blob must name one nobody named before: its seed
        // is its own. The others repeat, so that several children write the same key.
        let seed = if stage == Stage::BlobRenamed {
            1_000 + index
        } else {
            index % 37
        };
        let signal = scratch.0.join(format!("signal-{index}"));
        let child = spawn(&home, seed, stage, "hold:600000", &signal)?;
        running.push((child, signal));
        if running.len() == 8 {
            for (mut child, signal) in running.drain(..) {
                if wait_for(&signal, &mut child)? {
                    child.kill()?;
                    killed += 1;
                }
                child.wait()?;
            }
        }
    }
    for (mut child, signal) in running.drain(..) {
        if wait_for(&signal, &mut child)? {
            child.kill()?;
            killed += 1;
        }
        child.wait()?;
    }
    // Every child reaches its stage and is killed there.
    assert_eq!(
        killed, 200,
        "only {killed} of 200 children were killed at a stage"
    );
    let store = store_in(&home)?;
    assert_sound(&store)?;
    // Only temporary names and orphan blobs are left of the writes that did not end: the next
    // run writes every key again, and finds them all.
    for seed in 0..37 {
        let (key, result) = sample(&store, seed)?;
        store.put_record(&key, &result)?;
        assert!(matches!(store.find(&key), Found::Hit(_)), "seed {seed}");
    }
    assert_sound(&store)?;
    Ok(())
}

/// MIS-0055: the tree of an output directory is a blob like any other, written and read
/// verified; one that is not a tree is corrupt.
#[test]
fn a_tree_is_a_blob_written_and_read_back() -> Test {
    let scratch = Scratch::new("tree")?;
    let store = Store::new(&scratch.0, Options::default()).map_err(|p| p.to_string())?;
    let tree = codebase_cache::record::Tree {
        root: Some(codebase_cache::record::Directory::default()),
        children: Vec::new(),
    };
    let digest = store.put_tree(&tree).map_err(|p| p.to_string())?;
    assert!(store.has_blob(&digest));
    assert_eq!(digest, Digest::of(&tree.encode_to_vec()));
    assert_eq!(store.read_tree(&digest).map_err(|e| e.to_string())?, tree);
    // Bytes that are not a tree.
    let garbage = store.put_bytes(&[0xff, 0xff, 0xff, 0xff])?;
    assert!(matches!(
        store.read_tree(&garbage),
        Err(BlobError::Corrupt(_))
    ));
    Ok(())
}

// Review round 1 (MIS-0055): a name that exists is verified, and the store is private.

#[test]
fn a_put_replaces_a_blob_of_the_right_size_that_does_not_verify() -> Test {
    let scratch = Scratch::new("replace")?;
    let store = store_in(&scratch.0)?;
    let digest = store.put_bytes(b"hello blob")?;
    flip_a_byte(&blob_file(&store, &digest))?;
    let mut out = Vec::new();
    assert!(matches!(
        store.copy_to(&digest, &mut out),
        Err(BlobError::Corrupt(_))
    ));
    // The same content again: the name is there with the right size, and it is not the content.
    assert_eq!(store.put_bytes(b"hello blob")?, digest);
    let mut out = Vec::new();
    store.copy_to(&digest, &mut out)?;
    assert_eq!(out, b"hello blob");
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_store_is_the_owners_whatever_the_umask() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("private")?;
    let store = store_in(&scratch.0)?;
    let (key, result) = sample(&store, 9)?;
    store.put_record(&key, &result)?;
    let mode = |path: &Path| -> Result<u32, Box<dyn Error>> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o777)
    };
    for dir in ["", "cas", "ac", "tmp"] {
        assert_eq!(mode(&store.root().join(dir))?, 0o700, "`{dir}`");
    }
    let digest = result
        .output_files
        .first()
        .and_then(|f| f.digest.clone())
        .ok_or("no file")?;
    let blob = blob_file(&store, &digest);
    assert_eq!(mode(&blob)?, 0o400);
    assert_eq!(mode(blob.parent().ok_or("no parent")?)?, 0o700);
    Ok(())
}
