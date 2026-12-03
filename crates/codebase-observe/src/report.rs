//! The report of observe: the JSON document `codebase-observe/1` and its text lines.

use schemars::JsonSchema;
use serde::Serialize;

use crate::outputs::Outputs;
use crate::snapshot::Written;

/// The value of `schema`.
pub const SCHEMA: &str = "codebase-observe/1";

/// The writes of a task kept in the report; past them, `truncated` is true.
pub const MAX_WRITES: usize = 10_000;

/// The paths of a task printed in the text; the rest are counted.
pub const MAX_TEXT_PATHS: usize = 20;

/// Whether observe saw the whole run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Every task that started was observed.
    Complete,
    /// A snapshot was past a hard limit: observe stopped there.
    TooLarge,
    /// Observe could not work (no git work tree, no `git`, a listing that failed).
    Unavailable,
    /// Ctrl-C stopped the run, and observe with it.
    Interrupted,
}

/// What happened to a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// Present after the task and not before.
    Created,
    /// Present before and after, with a field of its metadata changed.
    Modified,
    /// Present before and not after.
    Removed,
    /// A file, a link or another kind of entry became another (a directory replaced by a link
    /// counts).
    TypeChanged,
}

impl Change {
    /// The word of the text lines.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Modified => "modified",
            Self::Removed => "removed",
            Self::TypeChanged => "type changed",
        }
    }
}

/// What a path is: after the task, or before it when it is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A regular file.
    File,
    /// A symbolic link (a junction on Windows), never followed.
    Link,
    /// Anything else: a directory git lists, a FIFO, a socket, a device. Never opened.
    Other,
    /// Below a directory component that is a link or not a directory: not looked at.
    UnderLink,
}

/// The hard limits of one snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Limits {
    /// The most paths a snapshot lists.
    pub max_entries: u64,
    /// The most bytes of path text a snapshot lists.
    pub max_path_bytes: u64,
}

/// One path a task wrote outside its outputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Write {
    /// Repository-relative, with `/`; a byte that is not UTF-8 is written `\xNN`.
    pub path: String,
    pub change: Change,
    pub kind: Kind,
    /// The path is not valid UTF-8, and `path` holds `\xNN` escapes; absent otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lossy: bool,
}

/// What observe saw of one task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TaskReport {
    /// The id of the task, as the summary writes it.
    pub task: String,
    /// False when the task never started (skipped, interrupted while waiting) or when observe
    /// had stopped before it ended.
    pub observed: bool,
    /// The task's `outputs`, as written.
    pub outputs: Vec<String>,
    /// The patterns of `outputs` the matcher cannot read: when there is one, no write of the
    /// task is hidden by its outputs.
    pub unreadable_outputs: Vec<String>,
    /// The writes outside the outputs, sorted by the bytes of their path; at most 10 000.
    pub writes: Vec<Write>,
    /// Every write outside the outputs, those past the first 10 000 included.
    pub total_writes: u64,
    /// More than 10 000 writes: `writes` holds the first ones.
    pub truncated: bool,
}

/// The measures of a run: the only fields that change from run to run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Stats {
    /// The paths of the largest snapshot.
    pub entries: u64,
    /// The bytes of path text of the largest snapshot.
    pub path_bytes: u64,
    /// The time spent listing the paths and taking the snapshots, every task included.
    pub snapshot_ms: u64,
    /// The time spent comparing the snapshots and building the reports.
    pub diff_ms: u64,
    /// The peak resident memory of the process (`VmHWM` of `/proc/self/status`), on Linux;
    /// `null` elsewhere.
    pub peak_rss_bytes: Option<u64>,
}

/// The files the tasks of a run wrote outside their declared outputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    title = "codebase run --observe, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-observe-1.json")
)]
pub struct Report {
    /// Always `codebase-observe/1`.
    #[schemars(extend("const" = "codebase-observe/1"))]
    pub schema: String,
    pub status: Status,
    /// Why observe did not see the whole run; absent when `status` is `complete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub limits: Limits,
    /// One per task of the plan, in its order, the built-in steps of a workflow first.
    pub tasks: Vec<TaskReport>,
    pub stats: Stats,
}

/// The paths left out of every task's report: those under the home of Codebase when it is in
/// the repository (`dirs`), and the report file itself (`files`), repository-relative.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Excluded {
    pub dirs: Vec<String>,
    pub files: Vec<String>,
}

/// The report of a task that ended, from the writes of its diff.
#[must_use]
pub fn task_report(
    task: &str,
    outputs: &Outputs,
    writes: Vec<Written>,
    excluded: &Excluded,
) -> TaskReport {
    let mut kept = Vec::new();
    let mut total: u64 = 0;
    for written in writes {
        let (path, lossy) = escape_path(&written.path);
        let text = String::from_utf8_lossy(&written.path);
        if outputs.covers(&text) || excluded.hides(&text) {
            continue;
        }
        total = total.saturating_add(1);
        if kept.len() < MAX_WRITES {
            kept.push(Write {
                path,
                change: written.change,
                kind: written.kind,
                lossy,
            });
        }
    }
    let truncated = total > u64::try_from(kept.len()).unwrap_or(u64::MAX);
    TaskReport {
        task: task.to_owned(),
        observed: true,
        outputs: outputs.written().to_vec(),
        unreadable_outputs: outputs.unreadable().to_vec(),
        writes: kept,
        total_writes: total,
        truncated,
    }
}

impl Excluded {
    /// Whether `path` is under one of `dirs` or is one of `files`.
    fn hides(&self, path: &str) -> bool {
        self.files.iter().any(|file| file == path)
            || self.dirs.iter().any(|dir| {
                path.strip_prefix(dir.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
    }
}

impl TaskReport {
    /// A task that was not observed.
    #[must_use]
    pub fn not_observed(task: &str, outputs: &Outputs) -> Self {
        Self {
            task: task.to_owned(),
            observed: false,
            outputs: outputs.written().to_vec(),
            unreadable_outputs: outputs.unreadable().to_vec(),
            writes: Vec::new(),
            total_writes: 0,
            truncated: false,
        }
    }
}

impl Report {
    /// The JSON form: two-space indentation, a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// The lines printed after the summary of the run.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut observed = 0_u64;
        let mut wrote = 0_u64;
        let mut files = 0_u64;
        for task in &self.tasks {
            if !task.observed {
                continue;
            }
            observed += 1;
            let id = escape_text(&task.task);
            if !task.unreadable_outputs.is_empty() {
                let patterns: Vec<String> = task
                    .unreadable_outputs
                    .iter()
                    .map(|p| format!("`{}`", escape_text(p)))
                    .collect();
                out.push_str(&format!(
                    "observe: {id}: outputs it cannot read, so none hides a write: {}\n",
                    patterns.join(", ")
                ));
            }
            if task.total_writes == 0 {
                continue;
            }
            wrote += 1;
            files = files.saturating_add(task.total_writes);
            out.push_str(&format!(
                "observe: {id} wrote {} outside its outputs\n",
                count(task.total_writes, "file", "files")
            ));
            for write in task.writes.iter().take(MAX_TEXT_PATHS) {
                out.push_str(&format!(
                    "  {:<9} {}\n",
                    write.change.text(),
                    escape_text(&write.path)
                ));
            }
            let shown = u64::try_from(task.writes.len().min(MAX_TEXT_PATHS)).unwrap_or(0);
            if task.total_writes > shown {
                out.push_str(&format!(
                    "  ... and {} more (see the report)\n",
                    task.total_writes - shown
                ));
            }
        }
        out.push_str(&format!(
            "observe: {} observed, {wrote} wrote outside {} outputs ({})\n",
            count(observed, "task", "tasks"),
            if wrote == 1 { "its" } else { "their" },
            count(files, "file", "files")
        ));
        out
    }
}

/// A path's bytes as text: a byte that is not part of valid UTF-8 is written `\xNN`; true when
/// there was one.
#[must_use]
pub fn escape_path(bytes: &[u8]) -> (String, bool) {
    let mut out = String::with_capacity(bytes.len());
    let mut lossy = false;
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for byte in chunk.invalid() {
            lossy = true;
            out.push_str(&format!("\\x{byte:02x}"));
        }
    }
    (out, lossy)
}

/// A text for a terminal: every control character but the tab written `\u{..}`, as the lines of
/// the tasks are (`docs/run.md`).
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// `1 file`, `2 files`.
fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The JSON Schema of the report, generated from its types.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Report);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
