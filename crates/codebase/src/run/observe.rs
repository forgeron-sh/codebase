//! `codebase run --observe` (MIS-0042, `docs/observe.md`): a snapshot of the repository's
//! working tree before the first attempt of each task and after its last, and the files it
//! wrote outside its declared outputs. The tasks run one at a time, so every change is the
//! task's. The listing comes from git (`codebase_vcs::list_paths`); the snapshots, the diff and
//! the report from `codebase-observe`.
//!
//! Observe never gates: when it cannot work, one line says so (`codebase: observe: <what>,
//! <why>`), the report carries the status, and the run goes on as it would have. The time it
//! takes is kept out of the tasks' timeouts and durations by the executor (`process`).

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use codebase_observe::{
    Excluded, LIMITS, Limits, Listing, Outputs, Report, SCHEMA, Snapshot, Stats, Status,
    TaskReport, TooLarge, task_report,
};

/// Test-only settings (`docs/observe.md`): they lower the hard limits of a snapshot, so that a
/// test reaches them without a repository of a million files. Never needed otherwise.
const TEST_MAX_ENTRIES: &str = "CODEBASE_OBSERVE_TEST_MAX_ENTRIES";
const TEST_MAX_PATH_BYTES: &str = "CODEBASE_OBSERVE_TEST_MAX_PATH_BYTES";

/// A task as observe sees it.
pub(super) struct Observed {
    /// The id, as the summary writes it.
    pub(super) id: String,
    /// The project directory, repository-relative (`.` for the root and the built-in steps).
    pub(super) project_dir: String,
    pub(super) outputs: Vec<String>,
}

pub(super) struct Observer {
    root: PathBuf,
    limits: Limits,
    excluded: Excluded,
    interrupted: Arc<AtomicBool>,
    /// The state of the working tree after the last task observed: the snapshot before the
    /// next one, since nothing of the run executes between them.
    current: Option<Snapshot>,
    /// No snapshot is taken any more: the status says why.
    stopped: bool,
    status: Status,
    reason: Option<String>,
    tasks: Vec<(String, Outputs)>,
    /// Whether each task's snapshot before was asked for.
    begun: Vec<bool>,
    reports: Vec<Option<TaskReport>>,
    stats: Stats,
}

/// The lowered limits of the test-only settings, else the hard limits.
fn limits() -> Limits {
    let read = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
    };
    Limits {
        max_entries: read(TEST_MAX_ENTRIES).unwrap_or(LIMITS.max_entries),
        max_path_bytes: read(TEST_MAX_PATH_BYTES).unwrap_or(LIMITS.max_path_bytes),
    }
}

/// `path` (relative to `root` when it is relative) as a repository-relative path with `/`, when
/// it is inside the repository; compared as written, no link resolved.
fn inside(root: &Path, path: &Path) -> Option<String> {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let rest = full.strip_prefix(root).ok()?;
    let mut parts: Vec<String> = Vec::new();
    for component in rest.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl Observer {
    pub(super) fn new(
        root: &Path,
        tasks: Vec<Observed>,
        report: Option<&Path>,
        interrupted: Arc<AtomicBool>,
    ) -> Self {
        let mut excluded = Excluded::default();
        if let Ok(home) = codebase_store::home_from_env(None)
            && let Some(dir) = inside(root, &home)
        {
            excluded.dirs.push(dir);
        }
        if let Some(file) = report.and_then(|report| inside(root, report)) {
            excluded.files.push(file);
        }
        let count = tasks.len();
        Self {
            root: root.to_path_buf(),
            limits: limits(),
            excluded,
            interrupted,
            current: None,
            stopped: false,
            status: Status::Complete,
            reason: None,
            tasks: tasks
                .into_iter()
                .map(|task| {
                    let outputs = Outputs::new(&task.project_dir, &task.outputs);
                    (task.id, outputs)
                })
                .collect(),
            begun: vec![false; count],
            reports: vec![None; count],
            stats: Stats::default(),
        }
    }

    /// Observe stops for the rest of the run; the line to say, if any.
    fn stop(&mut self, status: Status, reason: String, line: bool) -> Option<String> {
        self.stopped = true;
        self.current = None;
        self.status = status;
        let said = line.then(|| format!("codebase: observe: {reason}\n"));
        self.reason = Some(reason);
        said
    }

    /// Stops when Ctrl-C was received; true when stopped.
    fn stop_if_interrupted(&mut self) -> bool {
        if !self.stopped && self.interrupted.load(Ordering::Relaxed) {
            self.stop(
                Status::Interrupted,
                "Ctrl-C stopped the run before every task was observed".to_owned(),
                false,
            );
        }
        self.stopped
    }

    /// The paths of the working tree, or the line that says why observe stops.
    fn listing(&mut self) -> Result<Listing, Option<String>> {
        let listed = match codebase_vcs::list_paths(&self.root, self.limits.max_path_bytes) {
            Ok(listed) => listed,
            Err(error) => {
                return Err(self.stop(
                    Status::Unavailable,
                    format!(
                        "cannot list the files of the repository, {}; no task is observed from here on",
                        error.message
                    ),
                    true,
                ));
            }
        };
        let result = if listed.complete {
            Listing::new(listed.bytes, &self.limits)
        } else {
            Err(TooLarge::PathBytes {
                bytes: u64::try_from(listed.bytes.len()).unwrap_or(u64::MAX),
                limit: self.limits.max_path_bytes,
            })
        };
        result.map_err(|too_large| {
            self.stop(
                Status::TooLarge,
                format!("stopped, {too_large}; no task is observed from here on"),
                true,
            )
        })
    }

    fn count(&mut self, listing: &Listing) {
        let entries = u64::try_from(listing.len()).unwrap_or(u64::MAX);
        let bytes = u64::try_from(listing.path_bytes()).unwrap_or(u64::MAX);
        self.stats.entries = self.stats.entries.max(entries);
        self.stats.path_bytes = self.stats.path_bytes.max(bytes);
    }

    /// Immediately before the first attempt of the task at `task`: the snapshot before it,
    /// unless the one after the last task stands for it. The line to say, if any.
    pub(super) fn before(&mut self, task: usize) -> Option<String> {
        match self.begun.get_mut(task) {
            Some(begun) if !*begun => *begun = true,
            Some(_) | None => return None,
        }
        if self.stop_if_interrupted() || self.current.is_some() {
            return None;
        }
        let started = Instant::now();
        let listing = match self.listing() {
            Ok(listing) => listing,
            Err(line) => return line,
        };
        self.count(&listing);
        let flag = Arc::clone(&self.interrupted);
        let taken = Snapshot::take(&self.root, listing, &|| flag.load(Ordering::Relaxed));
        self.stats.snapshot_ms = self.stats.snapshot_ms.saturating_add(millis(started));
        match taken {
            Ok(snapshot) => self.current = Some(snapshot),
            Err(_) => {
                self.stop_if_interrupted();
            }
        }
        None
    }

    /// Once the task at `task` has finished (its last attempt ended): the snapshot after it and
    /// its report. The line to say, if any.
    pub(super) fn after(&mut self, task: usize) -> Option<String> {
        if !self.begun.get(task).copied().unwrap_or(false) || self.stop_if_interrupted() {
            return None;
        }
        let before = self.current.take()?;
        let started = Instant::now();
        let listing = match self.listing() {
            Ok(listing) => listing,
            Err(line) => return line,
        };
        self.count(&listing);
        let flag = Arc::clone(&self.interrupted);
        let advanced = before.advance(&self.root, listing, &|| flag.load(Ordering::Relaxed));
        self.stats.snapshot_ms = self.stats.snapshot_ms.saturating_add(millis(started));
        let Ok((snapshot, writes)) = advanced else {
            self.stop_if_interrupted();
            return None;
        };
        self.current = Some(snapshot);
        let started = Instant::now();
        if let (Some((id, outputs)), Some(slot)) =
            (self.tasks.get(task), self.reports.get_mut(task))
        {
            *slot = Some(task_report(id, outputs, writes, &self.excluded));
        }
        self.stats.diff_ms = self.stats.diff_ms.saturating_add(millis(started));
        None
    }

    /// The report of the run: every task in the order of the plan.
    pub(super) fn finish(mut self) -> Report {
        self.stop_if_interrupted();
        self.current = None;
        self.stats.peak_rss_bytes = peak_rss_bytes();
        let tasks = self
            .tasks
            .iter()
            .zip(self.reports)
            .map(|((id, outputs), report)| {
                report.unwrap_or_else(|| TaskReport::not_observed(id, outputs))
            })
            .collect();
        Report {
            schema: SCHEMA.to_owned(),
            status: self.status,
            reason: self.reason,
            limits: self.limits,
            tasks,
            stats: self.stats,
        }
    }
}

/// The peak resident memory of this process, `VmHWM` of `/proc/self/status` (Linux).
#[cfg(target_os = "linux")]
fn peak_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kb: u64 = line
        .trim_start_matches("VmHWM:")
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    kb.checked_mul(1024)
}

#[cfg(not(target_os = "linux"))]
fn peak_rss_bytes() -> Option<u64> {
    None
}

/// Writes the report to `path` (created or replaced); the line to say when it cannot.
pub(super) fn write_report(path: &Path, report: &Report) -> Option<String> {
    std::fs::write(path, report.to_json()).err().map(|error| {
        format!(
            "codebase: observe: the report cannot be written to `{}`, {error}\n",
            codebase_store::escape_control(&path.to_string_lossy())
        )
    })
}
