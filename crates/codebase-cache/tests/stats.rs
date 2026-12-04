//! Milestone J3 of MIS-0056 (DEC-0061 7): the counters each run writes in `cache/stats/`, and the
//! report `cache stats` makes of them.
//!
//! - a counter file is written under a temporary name and renamed, private to the owner, and read
//!   back as written;
//! - `read_stats` reads the files of the last 30 days, counts the ones it cannot read (garbage,
//!   a link, a directory, an unknown field, another schema, a name that is not a run id, a file
//!   too large) and skips them, never failing, and never follows a link;
//! - a run id that could leave the directory is refused;
//! - the report adds the runs up in total and per worktree, in a fixed order, and its JSON
//!   equals the committed `schema/codebase-cache-stats-1.json` document shape.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codebase_cache::store::stats::{self, Report, RunStats};
use codebase_cache::store::{Options, Store, Usage};

type Test = Result<(), Box<dyn Error>>;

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

fn store(home: &Path) -> Result<Store, Box<dyn Error>> {
    Ok(Store::new(home, Options::default())?)
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn day(days: u64) -> Duration {
    Duration::from_secs(days * 86_400)
}

fn run(id: &str, worktree: char, name: &str, time: u64) -> RunStats {
    RunStats {
        schema: stats::RUN_SCHEMA.to_owned(),
        run: id.to_owned(),
        time,
        worktree: worktree.to_string().repeat(64),
        name: name.to_owned(),
        hits: 3,
        misses: 2,
        uncacheable: 1,
        bytes_restored: 1000,
        bytes_stored: 400,
    }
}

fn names(home: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut all: Vec<String> = fs::read_dir(home.join("cache/stats"))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    Ok(all)
}

#[test]
fn a_counter_file_is_written_whole_private_and_read_back() -> Test {
    let scratch = Scratch::new("round")?;
    let store = store(&scratch.0)?;
    let now = SystemTime::now();
    let mine = run("20260101-1-1", 'a', "main", seconds(now));
    store.write_stats(&mine)?;
    assert_eq!(names(&scratch.0)?, vec!["20260101-1-1.json".to_owned()]);
    // No temporary name is left behind.
    let tmp = scratch.0.join("cache/tmp");
    assert!(!tmp.exists() || fs::read_dir(&tmp)?.next().is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(scratch.0.join("cache/stats/20260101-1-1.json"))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let dir = fs::metadata(scratch.0.join("cache/stats"))?
            .permissions()
            .mode();
        assert_eq!(dir & 0o777, 0o700);
    }
    let read = store.read_stats(now);
    assert_eq!(read.runs, vec![mine]);
    assert_eq!(read.unreadable, 0);
    Ok(())
}

#[test]
fn a_counter_file_written_again_under_the_same_id_replaces_the_first() -> Test {
    let scratch = Scratch::new("again")?;
    let store = store(&scratch.0)?;
    let now = SystemTime::now();
    store.write_stats(&run("same", 'a', "main", seconds(now)))?;
    let mut second = run("same", 'a', "main", seconds(now));
    second.hits = 99;
    store.write_stats(&second)?;
    let read = store.read_stats(now);
    assert_eq!(read.runs.len(), 1);
    assert_eq!(read.runs.first().map(|r| r.hits), Some(99));
    Ok(())
}

#[test]
fn the_last_thirty_days_are_read_and_older_files_are_skipped_without_a_count() -> Test {
    let scratch = Scratch::new("window")?;
    let store = store(&scratch.0)?;
    let now = SystemTime::now();
    store.write_stats(&run("recent", 'a', "main", seconds(now - day(29))))?;
    store.write_stats(&run("old", 'a', "main", seconds(now - day(31))))?;
    store.write_stats(&run("fresh", 'a', "main", seconds(now)))?;
    let read = store.read_stats(now);
    let mut ids: Vec<&str> = read.runs.iter().map(|r| r.run.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec!["fresh", "recent"]);
    assert_eq!(read.unreadable, 0);
    Ok(())
}

#[test]
fn files_that_cannot_be_read_are_counted_and_skipped_never_fatal() -> Test {
    let scratch = Scratch::new("bad")?;
    let store = store(&scratch.0)?;
    let now = SystemTime::now();
    store.write_stats(&run("good", 'a', "main", seconds(now)))?;
    let dir = scratch.0.join("cache/stats");
    let good = serde_json::to_string(&run("x", 'b', "other", seconds(now)))?;
    // Not JSON, an empty file, a field nobody knows, another schema, a worktree that is not a
    // digest, a run id that does not match the name, a file over the bound, a directory.
    fs::write(dir.join("garbage.json"), "not json")?;
    fs::write(dir.join("empty.json"), "")?;
    fs::write(
        dir.join("unknown.json"),
        good.replace("\"hits\"", "\"extra\":1,\"hits\""),
    )?;
    fs::write(
        dir.join("other.json"),
        good.replace(stats::RUN_SCHEMA, "codebase-cache-run/2"),
    )?;
    fs::write(
        dir.join("digest.json"),
        good.replace(&"b".repeat(64), "not-a-digest"),
    )?;
    fs::write(dir.join("mismatch.json"), &good)?;
    fs::write(dir.join("big.json"), " ".repeat(200_000))?;
    fs::create_dir(dir.join("dir.json"))?;
    // A name that is not a counter file is not one of them: left alone and not counted.
    fs::write(dir.join("notes.txt"), "hello")?;
    let read = store.read_stats(now);
    assert_eq!(read.runs.len(), 1, "{read:?}");
    assert_eq!(read.unreadable, 8, "{read:?}");
    assert!(dir.join("notes.txt").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_in_the_directory_is_counted_and_never_followed() -> Test {
    let scratch = Scratch::new("link")?;
    let store = store(&scratch.0)?;
    let now = SystemTime::now();
    store.write_stats(&run("good", 'a', "main", seconds(now)))?;
    let outside = scratch.0.join("outside.json");
    fs::write(
        &outside,
        serde_json::to_string(&run("link", 'c', "x", seconds(now)))?,
    )?;
    std::os::unix::fs::symlink(&outside, scratch.0.join("cache/stats/link.json"))?;
    let read = store.read_stats(now);
    assert_eq!(read.runs.len(), 1, "{read:?}");
    assert_eq!(read.unreadable, 1);
    assert!(outside.exists());
    Ok(())
}

#[test]
fn a_store_with_no_counters_reads_as_empty() -> Test {
    let scratch = Scratch::new("none")?;
    let store = store(&scratch.0)?;
    let read = store.read_stats(SystemTime::now());
    assert!(read.runs.is_empty());
    assert_eq!(read.unreadable, 0);
    // Reading made nothing.
    assert!(!scratch.0.join("cache").exists());
    Ok(())
}

#[test]
fn a_run_id_that_could_leave_the_directory_is_refused_and_nothing_is_written() -> Test {
    let scratch = Scratch::new("id")?;
    let store = store(&scratch.0)?;
    let now = seconds(SystemTime::now());
    for bad in [
        "",
        "../x",
        "a/b",
        "a\\b",
        ".hidden",
        "a b",
        "x.json",
        &"a".repeat(200),
    ] {
        assert!(
            store.write_stats(&run(bad, 'a', "main", now)).is_err(),
            "{bad:?} was accepted"
        );
    }
    assert!(!scratch.0.join("x").exists());
    assert!(!scratch.0.join("cache/x").exists());
    Ok(())
}

fn report() -> Report {
    let now = 1_800_000_000;
    let mut runs = vec![
        run("r1", 'a', "main", now),
        run("r2", 'a', "main", now),
        run("r3", 'b', "feature", now),
    ];
    if let Some(last) = runs.last_mut() {
        last.hits = 10;
        last.misses = 0;
        last.uncacheable = 0;
        last.bytes_restored = 5000;
        last.bytes_stored = 0;
    }
    Report::build(
        "/home/x/cache",
        Usage {
            records: 4,
            blobs: 9,
            bytes: 123_456,
        },
        10 << 30,
        &stats::Counters {
            runs,
            unreadable: 2,
        },
    )
}

#[test]
fn the_report_adds_up_in_total_and_per_worktree_in_a_fixed_order() -> Test {
    let report = report();
    let json: serde_json::Value = serde_json::from_str(&report.to_json())?;
    let at = |pointer: &str| json.pointer(pointer).cloned().unwrap_or_default();
    assert_eq!(at("/schema"), "codebase-cache-stats/1");
    assert_eq!(at("/window_days"), 30);
    assert_eq!(at("/store/records"), 4);
    assert_eq!(at("/store/blobs"), 9);
    assert_eq!(at("/store/bytes"), 123_456);
    assert_eq!(at("/store/limit_bytes"), 10_u64 << 30);
    assert_eq!(at("/runs/runs"), 3);
    assert_eq!(at("/runs/hits"), 16);
    assert_eq!(at("/runs/misses"), 4);
    assert_eq!(at("/runs/uncacheable"), 2);
    assert_eq!(at("/runs/bytes_restored"), 7000);
    assert_eq!(at("/runs/bytes_stored"), 800);
    assert_eq!(at("/unreadable"), 2);
    assert_eq!(at("/worktrees").as_array().map(Vec::len), Some(2));
    // Sorted by name: `feature` before `main`.
    assert_eq!(at("/worktrees/0/name"), "feature");
    assert_eq!(at("/worktrees/0/hits"), 10);
    assert_eq!(at("/worktrees/1/name"), "main");
    assert_eq!(at("/worktrees/1/runs"), 2);
    assert_eq!(at("/worktrees/1/hits"), 6);
    assert_eq!(at("/worktrees/1/worktree"), "a".repeat(64));
    // The same input gives the same bytes.
    assert_eq!(report.to_json(), self::report().to_json());
    Ok(())
}

#[test]
fn the_text_says_the_store_the_window_and_each_worktree() {
    let text = report().to_text();
    assert!(text.contains("4 records, 9 blobs"), "{text}");
    assert!(text.contains("120.5 KiB"), "{text}");
    assert!(text.contains("limit 10.0 GiB"), "{text}");
    assert!(text.contains("last 30 days: 3 runs, 16 hits, 4 misses, 2 not cached"));
    assert!(text.contains("feature"), "{text}");
    assert!(text.contains(&"a".repeat(12)), "{text}");
    assert!(!text.contains(&"a".repeat(13)), "{text}");
    assert!(text.contains("2 counter files could not be read"), "{text}");
}

#[test]
fn a_name_with_control_characters_is_escaped_in_the_text() {
    let mut runs = vec![run("r1", 'a', "bad\u{1b}[31mname", 1)];
    let report = Report::build(
        "/h/cache",
        Usage::default(),
        0,
        &stats::Counters {
            runs: std::mem::take(&mut runs),
            unreadable: 0,
        },
    );
    assert!(!report.to_text().contains('\u{1b}'), "{}", report.to_text());
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/codebase-cache-stats-1.json"),
    )?;
    assert_eq!(
        committed,
        stats::json_schema(),
        "schema/codebase-cache-stats-1.json is out of date: regenerate it with \
         `cargo run -p codebase-cache --example generate-stats-schema > \
         schema/codebase-cache-stats-1.json`"
    );
    Ok(())
}
