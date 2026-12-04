//! The counters of the runs and the report of `codebase cache stats` (MIS-0056 J3, DEC-0061 7).
//!
//! Each run with the cache on writes one file `stats/<run id>.json` at its end: what its tasks
//! did (hits, misses, tasks that cannot be cached), the bytes it restored and stored, the digest
//! of the path of its worktree and the name of that directory, and the time. A file is written
//! under a temporary name, synced and renamed, so a process killed on the way leaves none, and is
//! read back with every field checked: a file that is not what a run writes is counted and
//! skipped, never followed if it is a link, never fatal. The collection removes the files older
//! than 90 days; the report reads those of the last 30.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Problem, Store, Usage, is_hex_digest};
use crate::size;

/// The `schema` of a counter file.
pub const RUN_SCHEMA: &str = "codebase-cache-run/1";

/// The `schema` of the report.
pub const REPORT_SCHEMA: &str = "codebase-cache-stats/1";

/// The report reads the runs of this many days.
pub const WINDOW_DAYS: u64 = 30;

/// A counter file over this is not one a run wrote.
const MAX_FILE: u64 = 64 * 1024;

/// The longest run id.
const MAX_ID: usize = 100;

/// What one run did with the cache.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStats {
    pub schema: String,
    /// The id of the run: letters, digits, `-` and `_`, the name of the file.
    pub run: String,
    /// When the run ended, in seconds since 1970.
    pub time: u64,
    /// The digest of the path of the root of the worktree, 64 hexadecimal digits.
    pub worktree: String,
    /// The name of the directory of the root of the worktree.
    pub name: String,
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    pub bytes_restored: u64,
    pub bytes_stored: u64,
}

/// Whether `text` can be the name of a counter file: no separator, no dot, bounded.
fn is_run_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ID
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl RunStats {
    /// Whether the fields are what a run writes.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.schema == RUN_SCHEMA
            && is_run_id(&self.run)
            && is_hex_digest(&self.worktree)
            && self.name.len() <= 255
    }
}

/// What the counter files held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// The runs of the window, oldest first.
    pub runs: Vec<RunStats>,
    /// The files that are not what a run writes: counted and skipped.
    pub unreadable: u64,
}

impl Store {
    /// Writes the counters of a run: under a temporary name, synced, then renamed to
    /// `stats/<run>.json`, so that the file is whole or absent.
    ///
    /// # Errors
    ///
    /// The fields are not valid (a run id that could leave the directory), or the disk refuses.
    pub fn write_stats(&self, run: &RunStats) -> Result<(), Problem> {
        if !run.is_valid() {
            return Err(Problem::unusable(format!(
                "the counters of run `{}` are not valid",
                run.run.escape_debug()
            )));
        }
        let text = serde_json::to_string(run)
            .map_err(|error| Problem::unusable(format!("counters cannot be written: {error}")))?;
        let dir = self.ensure_dir(&["stats"])?;
        let (tmp, mut file) = self.tmp_file()?;
        let done = file
            .write_all(format!("{text}\n").as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&tmp, dir.join(format!("{}.json", run.run))));
        if let Err(error) = done {
            fs::remove_file(&tmp).ok();
            return Err(Problem::unusable(format!(
                "`stats/{}.json` cannot be written: {error}",
                run.run
            )));
        }
        Ok(())
    }

    /// The counters of the last [`WINDOW_DAYS`] days before `now`. A file that is not a counter
    /// file of a run (garbage, a link, a directory, a field nobody knows, a name that is not its
    /// run id, over the bound) is counted in `unreadable` and skipped; a file older than the
    /// window is skipped without a count. Never fails, never follows a link, makes nothing.
    #[must_use]
    pub fn read_stats(&self, now: SystemTime) -> Counters {
        let mut found = Counters::default();
        let dir = self.root.join("stats");
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_dir() => {}
            Ok(_) => {
                found.unreadable = 1;
                return found;
            }
            Err(_) => return found,
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            return found;
        };
        let since = now
            .checked_sub(Duration::from_secs(WINDOW_DAYS * 86_400))
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                found.unreadable += 1;
                continue;
            };
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            match read_one(&entry.path(), id) {
                Some(run) if run.time >= since => found.runs.push(run),
                Some(_) => {}
                None => found.unreadable += 1,
            }
        }
        found
            .runs
            .sort_by(|a, b| (a.time, &a.run).cmp(&(b.time, &b.run)));
        found
    }
}

/// The counters of the file `path` named `<id>.json`, when it is a regular file a run wrote.
fn read_one(path: &std::path::Path, id: &str) -> Option<RunStats> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let run: RunStats = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    (run.is_valid() && run.run == id).then_some(run)
}

/// The store, as the report says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct StoreUse {
    pub records: u64,
    pub blobs: u64,
    /// The bytes of the records and the blobs.
    pub bytes: u64,
    /// `[cache] max_size`, or 10 GiB.
    pub limit_bytes: u64,
}

/// What the runs of a set did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Totals {
    pub runs: u64,
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    pub bytes_restored: u64,
    pub bytes_stored: u64,
}

impl Totals {
    fn add(&mut self, run: &RunStats) {
        self.runs += 1;
        self.hits = self.hits.saturating_add(run.hits);
        self.misses = self.misses.saturating_add(run.misses);
        self.uncacheable = self.uncacheable.saturating_add(run.uncacheable);
        self.bytes_restored = self.bytes_restored.saturating_add(run.bytes_restored);
        self.bytes_stored = self.bytes_stored.saturating_add(run.bytes_stored);
    }

    fn line(&self) -> String {
        format!(
            "{}, {}, {}, {} not cached; restored {}, stored {}",
            plural(self.runs, "run", "runs"),
            plural(self.hits, "hit", "hits"),
            plural(self.misses, "miss", "misses"),
            self.uncacheable,
            size::human(self.bytes_restored),
            size::human(self.bytes_stored)
        )
    }
}

/// What the runs of one worktree did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct WorktreeUse {
    /// The digest of the path of the root of the worktree.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub worktree: String,
    /// The name of its directory, as of its latest run.
    pub name: String,
    pub runs: u64,
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    pub bytes_restored: u64,
    pub bytes_stored: u64,
}

/// `codebase cache stats --format json`, schema `codebase-cache-stats/1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase cache stats, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-cache-stats-1.json")
)]
pub struct Report {
    #[schemars(extend("const" = "codebase-cache-stats/1"))]
    pub schema: String,
    /// The days the runs are counted over.
    pub window_days: u64,
    pub store: StoreUse,
    /// The runs of the window, all worktrees.
    pub runs: Totals,
    /// The same, one entry per worktree, by name.
    pub worktrees: Vec<WorktreeUse>,
    /// Counter files that could not be read: skipped.
    pub unreadable: u64,
    /// Where the store is, for the text.
    #[serde(skip)]
    #[schemars(skip)]
    path: String,
}

fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// A name for a terminal: control characters written out.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

impl Report {
    /// The report of a store at `path` holding `usage`, with the limit `limit_bytes`, over the
    /// runs of `counters`.
    #[must_use]
    pub fn build(path: &str, usage: Usage, limit_bytes: u64, counters: &Counters) -> Self {
        let mut runs = Totals::default();
        let mut by: BTreeMap<&str, (u64, &str, Totals)> = BTreeMap::new();
        for run in &counters.runs {
            runs.add(run);
            let entry = by
                .entry(run.worktree.as_str())
                .or_insert_with(|| (run.time, run.name.as_str(), Totals::default()));
            if run.time >= entry.0 {
                entry.0 = run.time;
                entry.1 = run.name.as_str();
            }
            entry.2.add(run);
        }
        let mut worktrees: Vec<WorktreeUse> = by
            .into_iter()
            .map(|(worktree, (_, name, totals))| WorktreeUse {
                worktree: worktree.to_owned(),
                name: name.to_owned(),
                runs: totals.runs,
                hits: totals.hits,
                misses: totals.misses,
                uncacheable: totals.uncacheable,
                bytes_restored: totals.bytes_restored,
                bytes_stored: totals.bytes_stored,
            })
            .collect();
        worktrees.sort_by(|a, b| (&a.name, &a.worktree).cmp(&(&b.name, &b.worktree)));
        Self {
            schema: REPORT_SCHEMA.to_owned(),
            window_days: WINDOW_DAYS,
            store: StoreUse {
                records: usage.records,
                blobs: usage.blobs,
                bytes: usage.bytes,
                limit_bytes,
            },
            runs,
            worktrees,
            unreadable: counters.unreadable,
            path: path.to_owned(),
        }
    }

    /// The JSON form: two-space indentation, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// The text form.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "task cache at {}\nstore: {}, {}, {} (limit {})\nlast {} days: {}\n",
            plain(&self.path),
            plural(self.store.records, "record", "records"),
            plural(self.store.blobs, "blob", "blobs"),
            size::human(self.store.bytes),
            size::human(self.store.limit_bytes),
            self.window_days,
            self.runs.line()
        );
        if !self.worktrees.is_empty() {
            text.push_str("worktrees:\n");
        }
        for tree in &self.worktrees {
            let totals = Totals {
                runs: tree.runs,
                hits: tree.hits,
                misses: tree.misses,
                uncacheable: tree.uncacheable,
                bytes_restored: tree.bytes_restored,
                bytes_stored: tree.bytes_stored,
            };
            text.push_str(&format!(
                "  {} {}: {}\n",
                plain(&tree.name),
                tree.worktree.chars().take(12).collect::<String>(),
                totals.line()
            ));
        }
        if self.unreadable > 0 {
            text.push_str(&format!(
                "{} could not be read and was skipped\n",
                plural(self.unreadable, "counter file", "counter files")
            ));
        }
        text
    }
}

/// The JSON Schema of `codebase-cache-stats/1`, as `schema/codebase-cache-stats-1.json` holds it.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Report);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
