//! The JUnit reports of a task with `reports` (MIS-0041, `docs/run.md`, "Reports"): after each
//! attempt has ended, and before its retry starts, the files each glob matches are found and
//! read, and their cases kept for the run's JSON. Nothing here writes, moves or deletes a file.
//!
//! Finding: the walk starts at the literal directory prefix of the glob (its segments before
//! the first one holding `*`, `?`, `[` or `{`), inside the project's directory; it follows no
//! symbolic link (a link the glob matches is recorded, a link on the prefix is not entered) and
//! stops at [`MAX_FILES`] files per attempt. Reading: a file is this attempt's when its
//! modification time is not earlier than the start of the attempt, truncated to the whole
//! second, and it is not the file (length, modification time, content) read for an earlier
//! attempt of the task; any other is `stale`. A file over [`MAX_FILE`] bytes, or one that
//! would take the attempt past [`MAX_ATTEMPT`] bytes, is not read.
//!
//! The state of the task and the exit code of the run never depend on what is found here.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codebase_junit::{Case, Outcome, merge, parse, renumber};
use codebase_run::codes;
use codebase_run::document::{
    ReportFile, ReportStatus, TestAttempt, TestCase, TestOutcome, TestTotals, Tests,
};
use codebase_store::escape_control;

/// The files read for one attempt at most.
pub(super) const MAX_FILES: usize = 100;
/// The bytes of one report file at most.
pub(super) const MAX_FILE: u64 = 16 * 1024 * 1024;
/// The bytes read for one attempt at most.
pub(super) const MAX_ATTEMPT: u64 = 64 * 1024 * 1024;

/// A file already read: its length, its modification time and the SHA-256 of its content.
#[derive(Clone, PartialEq, Eq)]
struct Fingerprint {
    length: u64,
    modified: Option<SystemTime>,
    sha256: String,
}

/// The reports of one task across its attempts.
pub(super) struct TaskReports {
    /// The id of the task, escaped for the terminal.
    id: String,
    /// The project's directory, relative to the root of the repository, with `/`.
    project: String,
    /// The project's directory on disk.
    dir: PathBuf,
    /// The globs, after `junit:`.
    globs: Vec<String>,
    /// The attempt that runs and its start, truncated to the whole second.
    started: Option<(u32, SystemTime)>,
    /// The files read for the earlier attempts.
    read: Vec<Fingerprint>,
    files: Vec<ReportFile>,
    attempts: Vec<(u32, Vec<Case>)>,
}

/// The start of an attempt, truncated to the whole second.
fn truncated(time: SystemTime) -> SystemTime {
    time.duration_since(UNIX_EPOCH).map_or(UNIX_EPOCH, |since| {
        UNIX_EPOCH + Duration::from_secs(since.as_secs())
    })
}

/// Whether a segment of a glob holds a glob character.
fn has_glob(segment: &str) -> bool {
    segment.contains(['*', '?', '[', '{'])
}

/// What the walk found for one glob.
enum Found {
    File(String),
    /// A symbolic link the glob matches, or one on its literal prefix: not followed.
    Link(String),
}

impl TaskReports {
    /// The reports of a task whose directory is `dir`, `project` from the root of the
    /// repository, or `None` when it has no `reports` entry of a known kind.
    pub(super) fn new(id: String, project: &str, dir: PathBuf, entries: &[String]) -> Option<Self> {
        let globs: Vec<String> = entries
            .iter()
            .filter_map(|entry| entry.strip_prefix("junit:"))
            .map(|glob| glob.replace('\\', "/"))
            .collect();
        if globs.is_empty() {
            return None;
        }
        let project = project.replace('\\', "/").trim_matches('/').to_owned();
        Some(Self {
            id,
            project,
            dir,
            globs,
            started: None,
            read: Vec::new(),
            files: Vec::new(),
            attempts: Vec::new(),
        })
    }

    /// The path of `relative` (to the project) from the root of the repository, with `/`.
    fn shown(&self, relative: &str) -> String {
        if self.project.is_empty() || self.project == "." {
            relative.to_owned()
        } else {
            format!("{}/{relative}", self.project)
        }
    }

    /// Attempt `attempt` starts now.
    pub(super) fn start(&mut self, attempt: u32, now: SystemTime) {
        self.started = Some((attempt, truncated(now)));
    }

    /// Records a problem of `path` (from the root) and returns its line for standard error.
    fn problem(&mut self, attempt: u32, path: String, code: &str, why: String) -> String {
        let line = format!(
            "codebase: warning[{code}]: {}: report `{}` of attempt {attempt}: {why}; see docs/run.md\n",
            self.id,
            escape_control(&path)
        );
        self.files.push(ReportFile {
            path,
            attempt,
            status: ReportStatus::Error,
            error: Some(why),
            code: Some(code.to_owned()),
        });
        line
    }

    /// The attempt that started last has ended: its reports are found and read. Returns the
    /// lines to say on standard error.
    pub(super) fn end(&mut self, attempt: u32) -> Vec<String> {
        let Some((started_attempt, start)) = self.started.take() else {
            return Vec::new();
        };
        if started_attempt != attempt {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut found: Vec<Found> = Vec::new();
        for glob in self.globs.clone() {
            let before = found.len();
            // One more than the limit: whether the limit is passed.
            walk(&self.dir, &glob, &mut found, MAX_FILES.saturating_add(1));
            if found.len() == before {
                let path = self.shown(&glob);
                lines.push(self.problem(
                    attempt,
                    path,
                    codes::REPORT_NONE,
                    "no file matches".to_owned(),
                ));
            }
            if found.len() > MAX_FILES {
                let path = self.shown(&glob);
                lines.push(self.problem(
                    attempt,
                    path,
                    codes::REPORT_LIMIT,
                    format!(
                        "more than {MAX_FILES} files match in one attempt; the first {MAX_FILES} are read"
                    ),
                ));
                found.truncate(MAX_FILES);
                break;
            }
        }
        let mut cases = Vec::new();
        let mut total: u64 = 0;
        let mut read_now = Vec::new();
        for item in found {
            let relative = match item {
                Found::Link(relative) => {
                    let path = self.shown(&relative);
                    lines.push(self.problem(
                        attempt,
                        path,
                        codes::REPORT_UNREADABLE,
                        "a symbolic link, which is not followed".to_owned(),
                    ));
                    continue;
                }
                Found::File(relative) => relative,
            };
            let path = self.shown(&relative);
            let file = self.dir.join(&relative);
            let metadata = match fs::symlink_metadata(&file) {
                Ok(metadata) => metadata,
                Err(error) => {
                    lines.push(self.problem(
                        attempt,
                        path,
                        codes::REPORT_UNREADABLE,
                        format!("it cannot be read: {error}"),
                    ));
                    continue;
                }
            };
            let modified = metadata.modified().ok();
            if modified.is_none_or(|time| time < start) {
                self.files.push(stale(path, attempt));
                continue;
            }
            if metadata.len() > MAX_FILE {
                lines.push(self.problem(
                    attempt,
                    path,
                    codes::REPORT_LIMIT,
                    format!(
                        "it is larger than {} MiB and is not read",
                        MAX_FILE / 1024 / 1024
                    ),
                ));
                continue;
            }
            if total.saturating_add(metadata.len()) > MAX_ATTEMPT {
                lines.push(self.problem(
                    attempt,
                    path,
                    codes::REPORT_LIMIT,
                    format!(
                        "the {} MiB read in one attempt are reached; it is not read",
                        MAX_ATTEMPT / 1024 / 1024
                    ),
                ));
                continue;
            }
            let bytes = match read_at_most(&file, MAX_FILE) {
                Ok(bytes) => bytes,
                Err(error) => {
                    lines.push(self.problem(
                        attempt,
                        path,
                        codes::REPORT_UNREADABLE,
                        format!("it cannot be read: {error}"),
                    ));
                    continue;
                }
            };
            total = total.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
            let fingerprint = Fingerprint {
                length: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                modified,
                sha256: codebase_template::sha256_hex(&bytes),
            };
            if self.read.contains(&fingerprint) {
                self.files.push(stale(path, attempt));
                continue;
            }
            read_now.push(fingerprint);
            match parse(&bytes) {
                Ok(found) => {
                    cases.extend(found);
                    self.files.push(ReportFile {
                        path,
                        attempt,
                        status: ReportStatus::Read,
                        error: None,
                        code: None,
                    });
                }
                Err(error) => {
                    lines.push(self.problem(attempt, path, codes::REPORT_INVALID, error.what));
                }
            }
        }
        self.read.extend(read_now);
        renumber(&mut cases);
        if !cases.is_empty() {
            self.attempts.push((attempt, cases));
        }
        lines
    }

    /// The reports and the tests of the task, for the run's JSON.
    pub(super) fn tests(&self) -> Tests {
        let cases: Vec<TestCase> = merge(&self.attempts)
            .into_iter()
            .map(|test| TestCase {
                suites: test.suites,
                classname: test.classname,
                name: test.name,
                occurrence: test.occurrence,
                outcome: outcome(test.outcome),
                attempts: test
                    .attempts
                    .into_iter()
                    .map(|(attempt, result)| TestAttempt {
                        attempt,
                        outcome: outcome(result),
                    })
                    .collect(),
                message: test.message,
            })
            .collect();
        Tests {
            reports: self.files.clone(),
            totals: TestTotals::of(&cases),
            cases,
        }
    }
}

fn stale(path: String, attempt: u32) -> ReportFile {
    ReportFile {
        path,
        attempt,
        status: ReportStatus::Stale,
        error: None,
        code: None,
    }
}

fn outcome(outcome: Outcome) -> TestOutcome {
    match outcome {
        Outcome::Passed => TestOutcome::Passed,
        Outcome::Failed => TestOutcome::Failed,
        Outcome::Skipped => TestOutcome::Skipped,
        Outcome::Flaky => TestOutcome::Flaky,
    }
}

/// The bytes of `file`, at most `limit` (a file that grew since its size was read is cut,
/// and then fails to parse).
fn read_at_most(file: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(file)?.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Adds to `found` what `glob` matches under `dir`, in name order, up to `limit` entries in
/// all.
fn walk(dir: &Path, glob: &str, found: &mut Vec<Found>, limit: usize) {
    let segments: Vec<&str> = glob
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    let literal = segments.iter().take_while(|s| !has_glob(s)).count();
    let prefix: Vec<&str> = segments.iter().take(literal).copied().collect();
    // The literal prefix: no link on it is entered.
    let mut start = dir.to_path_buf();
    let mut relative = String::new();
    for (index, segment) in prefix.iter().enumerate() {
        start.push(segment);
        if !relative.is_empty() {
            relative.push('/');
        }
        relative.push_str(segment);
        match fs::symlink_metadata(&start) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                push(found, Found::Link(relative), limit);
                return;
            }
            Ok(metadata) if index + 1 == prefix.len() && literal == segments.len() => {
                // The glob is a plain path: that file, if it is one.
                if metadata.is_file() {
                    push(found, Found::File(relative), limit);
                }
                return;
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
    if literal == segments.len() {
        return;
    }
    let deep = segments.iter().skip(literal).any(|s| *s == "**");
    let depth = segments.len().saturating_sub(literal);
    let mut stack = vec![(start, relative, 0_usize)];
    let mut matched = Vec::new();
    while let Some((path, relative, level)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        let mut names: Vec<(String, fs::FileType)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let kind = entry.file_type().ok()?;
                Some((entry.file_name().to_string_lossy().into_owned(), kind))
            })
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        // Directories are visited in name order: pushed in reverse.
        for (name, kind) in names.iter().rev() {
            let child = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            if kind.is_dir() && (deep || level + 1 < depth) {
                stack.push((path.join(name), child, level + 1));
            }
        }
        for (name, kind) in &names {
            let child = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            if !codebase_model::glob_matches(glob, &child) {
                continue;
            }
            if kind.is_symlink() {
                matched.push(Found::Link(child));
            } else if kind.is_file() {
                matched.push(Found::File(child));
            }
        }
        if found.len().saturating_add(matched.len()) >= limit {
            break;
        }
    }
    for item in matched {
        let already = found.iter().any(|f| match (f, &item) {
            (Found::File(a), Found::File(b)) | (Found::Link(a), Found::Link(b)) => a == b,
            (Found::File(_), Found::Link(_)) | (Found::Link(_), Found::File(_)) => false,
        });
        if already {
            continue;
        }
        push(found, item, limit);
    }
}

fn push(found: &mut Vec<Found>, item: Found, limit: usize) {
    if found.len() < limit {
        found.push(item);
    }
}
