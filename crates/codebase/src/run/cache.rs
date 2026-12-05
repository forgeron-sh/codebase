//! `codebase run` with the local task cache (MIS-0055, DEC-0063, DEC-0064): what is looked up
//! when a task is ready, restored on a hit, and stored once a miss succeeded.
//!
//! The cache is on by default (MIS-0061, DEC-0066): `--no-cache`, `[cache] enabled = false` of
//! `$CODEBASE_HOME/config.toml` without `--cache`, or `[cache] enabled = false` in the contract
//! of the repository turn it off (`run::cache_for`). While it is on, the run holds the store lock
//! shared from here until it ends. For each task, in the order the scheduler asks:
//!
//! 1. the key is computed when the task is ready, from the files of the repository as they are
//!    then (`gather`); the files are listed again whenever a task has ended since the last list,
//!    since a task may have written files other tasks read, except after a hit that left the
//!    listing as git would give it (MIS-0067), and the digest of a file is read from the stat
//!    cache while its stat is the same (`docs/cache.md`);
//! 2. a record of the key that passes every check ([`restore::plan`]) is restored: the paths the
//!    outputs cover are deleted, the recorded ones are written, the logs are replayed, and the
//!    task ends `ok` with no attempt;
//! 3. otherwise the task runs as without a cache, its two logs captured as they are read; when it
//!    ended `ok` on its only attempt, and the key computed again from the files as they are then
//!    equals the first (C7), its outputs, logs and key are stored, the record last.
//!
//! What is never stored, and why, is in `docs/cache.md`; each task's result is in the `cache`
//! of the run's JSON.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use codebase_cache::key::why::{NO_EARLIER, first_difference};
use codebase_cache::key::{Components, Sum, decode, key, preimage};
use codebase_cache::record::ActionResult;
use codebase_cache::stat::StatCache;
use codebase_cache::store::stats::{self, RunStats};
use codebase_cache::store::{Found, Lock, Options, Stage, Store, codes};
use codebase_model::Workspace;
use codebase_model::contract::Contract;
use codebase_plan::Task as PlanTask;
use codebase_run::State;
use codebase_run::document::{CacheResult, CacheStatus};
use codebase_tools::Platform;

use super::output::Stream;
use super::remote::Level;
use crate::cache::capture::{self, Failure};
use crate::cache::gather::{Gathered, Layout, Setup};
use crate::cache::outputs::{Limits, TaskOutputs, overlapping};
use crate::cache::restore::{self, Effect, LOG_LIMIT, Refusal};
use crate::cache::tree::{DiskTree, Tree};
use crate::exec::{Environment, System};

/// Said once, on standard error, when the cache is on (DEC-0066).
pub(super) const ON_LINE: &str =
    "codebase: the task cache is on (docs/cache.md; --no-cache turns it off)\n";

/// Said once when `--cache` asks for a cache the repository turned off (DEC-0066 3).
pub(super) const REPOSITORY_OFF_LINE: &str = "codebase: the task cache is off: the contract of this repository says `[cache] enabled = false` (docs/cache.md)\n";

/// Who turned the cache off, as `--summarize` says it (MIS-0061).
pub(super) mod off_reason {
    pub(in super::super) const REPOSITORY: &str =
        "the contract of this repository says `[cache] enabled = false`";
    pub(in super::super) const FLAG: &str = "--no-cache was given";
    pub(in super::super) const MACHINE: &str =
        "`[cache] enabled = false` in $CODEBASE_HOME/config.toml (add --cache for one run)";
    pub(in super::super) const NO_HOME: &str = "the home of the store cannot be found";
}

/// Said once when `--observe` turns the cache off for the run (DEC-0063 5).
pub(super) const OBSERVE_LINE: &str =
    "codebase: --observe runs every task for real: the task cache is not read or written\n";

/// After this long a run says that it waits for the store lock.
const LOCK_NOTICE_AFTER: Duration = Duration::from_secs(2);

/// Said once when a run waits for the store lock (a collection of the store holds it).
const LOCK_LINE: &str = "codebase: waiting for the task cache store (another process holds its lock; up to 10 minutes)\n";

/// How long a run waits for the store lock while a collection holds it, as installs wait.
const LOCK_WAIT: Duration = Duration::from_secs(600);

/// The reasons a task is not stored or not cached, as the run's JSON and `docs/cache.md` say.
mod reason {
    pub(super) const BUILTIN: &str = "a built-in step is never cached";
    pub(super) const NO_CACHE: &str = "the task says `cache = false`";
    pub(super) const INTERACTIVE: &str = "an interactive task is never cached";
    pub(super) const PERSISTENT: &str = "a persistent task is never cached";
    pub(super) const NEEDS_PERSISTENT: &str = "the task needs a persistent task";
    pub(super) const FAILED: &str = "the task failed";
    pub(super) const TIMED_OUT: &str = "the task timed out";
    pub(super) const FLAKY: &str = "the task passed only on a retry (flaky)";
    pub(super) const INTERRUPTED: &str = "the run was interrupted";
    pub(super) const NOT_RUN: &str = "the task did not run";
    pub(super) const INPUT_CHANGED: &str = "an input changed during the run";
    pub(super) const LOG_BOUND: &str = "a log is over the bound";
    pub(super) const OBSERVE: &str = "--observe runs every task for real";
    pub(super) const EVERYTHING: &str =
        "its outputs cover the whole project, or the repository: a restore would delete it";
    pub(super) const NOT_CLEANED: &str = "its outputs could not be cleaned before the run";
}

/// The two logs of a running task, as the pipes gave them, raw, up to [`LOG_LIMIT`] each.
#[derive(Default)]
pub(super) struct Logs {
    out: Mutex<Vec<u8>>,
    err: Mutex<Vec<u8>>,
    /// A log went over the bound: it is not stored.
    overflow: AtomicBool,
}

impl Logs {
    /// Keeps `bytes` of `stream`.
    pub(super) fn push(&self, stream: Stream, bytes: &[u8]) {
        let log = match stream {
            Stream::Out => &self.out,
            Stream::Err => &self.err,
        };
        let Ok(mut log) = log.lock() else {
            self.overflow.store(true, Ordering::Relaxed);
            return;
        };
        let room = usize::try_from(LOG_LIMIT)
            .unwrap_or(usize::MAX)
            .saturating_sub(log.len());
        if bytes.len() > room {
            self.overflow.store(true, Ordering::Relaxed);
            return;
        }
        log.extend_from_slice(bytes);
    }

    /// Logs already read, as a hit restores them.
    pub(super) fn of(out: Vec<u8>, err: Vec<u8>) -> Self {
        Self {
            out: Mutex::new(out),
            err: Mutex::new(err),
            overflow: AtomicBool::new(false),
        }
    }

    /// The two logs, or `None` when one went over the bound.
    pub(super) fn take(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.overflow.load(Ordering::Relaxed) {
            return None;
        }
        let out = self.out.lock().ok()?.clone();
        let err = self.err.lock().ok()?.clone();
        Some((out, err))
    }
}

/// What the cache needs of the run.
pub(super) struct Inputs<'a> {
    pub(super) root: PathBuf,
    pub(super) home: PathBuf,
    pub(super) platform: Platform,
    pub(super) contract: &'a Contract,
    pub(super) workspace: &'a Workspace,
    pub(super) toolchain: Sum,
    /// The tasks of the plan; the built-in steps come first in the run, `offset` of them.
    pub(super) tasks: &'a [PlanTask],
    pub(super) offset: usize,
    /// The id of each task of the run (built-in steps first), escaped for the terminal.
    pub(super) ids: Vec<String>,
    /// The remote level behind the local store, when the machine has one (MIS-0070).
    pub(super) remote: Option<Level>,
}

/// What was found of the key of a task that may be stored.
struct Pending {
    key: Sum,
    preimage: Vec<u8>,
}

/// What a lookup came to.
pub(super) enum Restore {
    /// The result was restored: replay these logs.
    Hit {
        stdout: Vec<u8>,
        stderr: Vec<u8>,
        lines: Vec<String>,
    },
    /// The task runs; these lines are said first.
    No(Vec<String>),
}

pub(super) struct Cache<'a> {
    on: Option<On<'a>>,
    results: Vec<Option<CacheResult>>,
}

/// Where the time of the cache went in a run: the keys (the files listed and read, hashed), the
/// reads of the store (a lookup, with the checks of a record), and the restores (the checks of
/// the files, the files written, the logs). With `CODEBASE_CACHE_TIMING` set, the run says it on
/// standard error at its end; it measures the cost of hashing (MIS-0056 J5).
#[derive(Default)]
struct Spent {
    keys: Duration,
    reads: Duration,
    restores: Duration,
}

/// The cache while it is used.
struct On<'a> {
    store: Store,
    home: PathBuf,
    _lock: Lock,
    /// The bytes restored by the hits of the run, and stored by its misses.
    restored: u64,
    stored: u64,
    /// Where the time of the cache went (`CODEBASE_CACHE_TIMING`, docs/cache.md).
    spent: Spent,
    root: PathBuf,
    platform: Platform,
    contract: &'a Contract,
    workspace: &'a Workspace,
    toolchain: Sum,
    inherited: Environment,
    system: System,
    tasks: &'a [PlanTask],
    offset: usize,
    ids: Vec<String>,
    /// For each task of the run, why it is never cached, when it is not.
    never: Vec<Option<String>>,
    outputs: Vec<Option<TaskOutputs>>,
    keys: HashMap<String, Option<Sum>>,
    tree: Option<DiskTree>,
    /// What the projects and the listing of `tree` say that every key shares: made with the
    /// listing, let go with it.
    layout: Option<Layout<'a>>,
    /// The digests of the files of this worktree (MIS-0067): loaded when the run starts, kept
    /// here while no tree holds them, saved when the run ends if something changed. Where it
    /// is saved, unless a test turned it off.
    stats: StatCache,
    stats_file: Option<PathBuf>,
    /// The files listed by the last tree let go, to drop the digests of the paths that are no
    /// longer listed when the stat cache is saved.
    listed_last: Option<Vec<String>>,
    /// The digests the stat cache gave, and the files that were read, in the trees let go.
    stat_counts: (usize, usize),
    /// What the restore of a task that hit did to the listing, until the task ends.
    effects: Vec<Option<Effect>>,
    /// The hits restored whose end has not come yet.
    restoring: usize,
    flags: Flags,
    pending: Vec<Option<Pending>>,
    logs: Vec<Option<Arc<Logs>>>,
    /// For each task of the run that missed, why (`--summarize`, `cache.miss`).
    missed: Vec<Option<String>>,
    /// The remote level (MIS-0070).
    remote: Option<Level>,
}

#[cfg(debug_assertions)]
fn hook(stage: Stage) -> Result<(), String> {
    let name = match stage {
        Stage::BlobSynced => "blob-synced",
        Stage::BlobRenamed => "blob-renamed",
        Stage::RecordSynced => "record-synced",
        Stage::RecordRenamed => "record-renamed",
        Stage::GcRecordRemoved => "gc-record-removed",
        Stage::GcBlobRemoved => "gc-blob-removed",
    };
    match std::env::var("CODEBASE_TEST_CACHE_FAIL") {
        Ok(value) if value == name => Err(format!("the disk refused the write at `{name}`")),
        Ok(_) | Err(_) => Ok(()),
    }
}

/// The hook a debug build gives the store, so that a test can fail a write as a full disk would
/// (`CODEBASE_TEST_CACHE_FAIL=<stage>`); none in a release build.
fn test_hook() -> Option<fn(Stage) -> Result<(), String>> {
    #[cfg(debug_assertions)]
    {
        Some(hook)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// What a debug build reads of `CODEBASE_TEST_STAT`, a list of words that let a test run the
/// plan as the code did before MIS-0067 and see what the new code does: `off` neither reads nor
/// writes the stat cache, `fresh` lists the files again after every task that ended, `verify`
/// says on standard error what happened to the listing after each task that ended and, at the
/// end, how many digests the stat cache gave. A release build has none of it.
#[derive(Clone, Copy, Default)]
struct Flags {
    off: bool,
    fresh: bool,
    verify: bool,
}

fn flags() -> Flags {
    #[cfg(debug_assertions)]
    {
        let value = std::env::var("CODEBASE_TEST_STAT").unwrap_or_default();
        let has = |word: &str| value.split(',').any(|w| w == word);
        Flags {
            off: has("off"),
            fresh: has("fresh"),
            verify: has("verify"),
        }
    }
    #[cfg(not(debug_assertions))]
    {
        Flags::default()
    }
}

fn warning(code: &str, id: &str, what: &str, then: &str) -> String {
    format!(
        "codebase: warning[{code}]: {id}: {}; {then}; see docs/cache.md\n",
        codebase_store::escape_control(what)
    )
}

impl<'a> Cache<'a> {
    /// A run that does not use the cache, `count` tasks, each told why.
    pub(super) fn off(count: usize, why: &str) -> Self {
        Self {
            on: None,
            results: (0..count).map(|_| Some(CacheResult::off(why))).collect(),
        }
    }

    /// A run that does not use the cache because of `--observe`.
    pub(super) fn observed(count: usize) -> Self {
        Self::off(count, reason::OBSERVE)
    }

    /// Opens the store of the home and takes its lock, shared.
    ///
    /// # Errors
    ///
    /// The line to say when the store cannot be used: the run goes on without the cache.
    pub(super) fn open(inputs: Inputs<'a>) -> Result<Self, String> {
        let problem = |what: String| {
            format!(
                "codebase: warning[{}]: {what}; the task cache is not used for this run; see docs/cache.md\n",
                codes::UNUSABLE
            )
        };
        let store = Store::new(
            &inputs.home,
            Options {
                test_hook: test_hook(),
            },
        )
        .map_err(|p| {
            problem(format!(
                "[{}] {}",
                p.code,
                codebase_store::escape_control(&p.what)
            ))
        })?;
        let lock = store
            .lock_shared_noticing(LOCK_WAIT, LOCK_NOTICE_AFTER, &mut || {
                crate::print::stderr(LOCK_LINE);
            })
            .map_err(|p| {
                problem(format!(
                    "[{}] {}",
                    p.code,
                    codebase_store::escape_control(&p.what)
                ))
            })?;
        let count = inputs.offset + inputs.tasks.len();
        let mut never: Vec<Option<String>> = vec![None; count];
        let mut outputs: Vec<Option<TaskOutputs>> = (0..count).map(|_| None).collect();
        for slot in never.iter_mut().take(inputs.offset) {
            *slot = Some(reason::BUILTIN.to_owned());
        }
        // Where the store is, when it is inside the repository: nothing there is an output.
        let store_inside = [
            inputs.root.clone(),
            inputs.root.canonicalize().unwrap_or_default(),
        ]
        .iter()
        .find_map(|root| {
            store
                .root()
                .strip_prefix(root)
                .ok()
                .and_then(|path| path.to_str())
                .map(|path| path.replace('\\', "/"))
        })
        .filter(|path| !path.is_empty());
        for (position, task) in inputs.tasks.iter().enumerate() {
            let index = inputs.offset + position;
            if let Some(slot) = outputs.get_mut(index) {
                let mut mine = TaskOutputs::new(&task.cwd, &task.outputs);
                mine.set_store(store_inside.clone());
                *slot = Some(mine);
            }
        }
        for (position, task) in inputs.tasks.iter().enumerate() {
            let index = inputs.offset + position;
            let why = if task.cache == Some(false) {
                Some(reason::NO_CACHE.to_owned())
            } else if task.interactive == Some(true) {
                Some(reason::INTERACTIVE.to_owned())
            } else if task.persistent == Some(true) {
                Some(reason::PERSISTENT.to_owned())
            } else if task.needs.iter().any(|need| {
                inputs
                    .tasks
                    .iter()
                    .any(|other| &other.id == need && other.persistent == Some(true))
            }) {
                Some(reason::NEEDS_PERSISTENT.to_owned())
            } else if let Some(mine) = outputs.get(index).and_then(Option::as_ref) {
                if let Some(pattern) = mine.unreadable().first() {
                    Some(format!(
                        "an output pattern is not one the matcher reads: `{}`",
                        codebase_store::escape_control(pattern)
                    ))
                } else if let Some(why) = mine.guard(&inputs.root) {
                    Some(why)
                } else {
                    let others = inputs
                        .tasks
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != position)
                        .filter_map(|(other, task)| {
                            outputs
                                .get(inputs.offset + other)
                                .and_then(Option::as_ref)
                                .map(|o| (task.id.as_str(), o))
                        });
                    overlapping(mine, others).map(|other| {
                        format!(
                            "its outputs overlap those of {}",
                            codebase_store::escape_control(other)
                        )
                    })
                }
            } else {
                None
            };
            if let Some(slot) = never.get_mut(index) {
                *slot = why;
            }
        }
        let flags = flags();
        let stats_file = (!flags.off).then(|| StatCache::file_for(&inputs.home, &inputs.root));
        let stats = stats_file
            .as_deref()
            .map(StatCache::load)
            .unwrap_or_default();
        Ok(Self {
            results: vec![None; count],
            on: Some(On {
                store,
                home: inputs.home.clone(),
                _lock: lock,
                restored: 0,
                stored: 0,
                spent: Spent::default(),
                root: inputs.root,
                platform: inputs.platform,
                contract: inputs.contract,
                workspace: inputs.workspace,
                toolchain: inputs.toolchain,
                inherited: std::env::vars_os().collect(),
                system: System::host(),
                tasks: inputs.tasks,
                offset: inputs.offset,
                ids: inputs.ids,
                never,
                outputs,
                keys: HashMap::new(),
                tree: None,
                layout: None,
                stats,
                stats_file,
                listed_last: None,
                stat_counts: (0, 0),
                effects: (0..count).map(|_| None).collect(),
                restoring: 0,
                flags,
                pending: (0..count).map(|_| None).collect(),
                logs: (0..count).map(|_| None).collect(),
                missed: vec![None; count],
                remote: inputs.remote,
            }),
        })
    }

    /// What the cache did for each task of the run.
    pub(super) fn results(&self) -> Vec<Option<CacheResult>> {
        self.results
            .iter()
            .enumerate()
            .map(|(index, result)| {
                let detail = self
                    .on
                    .as_ref()
                    .and_then(|on| on.missed.get(index).cloned().flatten());
                result.clone().map(|result| {
                    if result.status == CacheStatus::Miss {
                        result.with_miss(detail)
                    } else {
                        result
                    }
                })
            })
            .collect()
    }

    /// The run is over: what the cache did for each task, and the lines to say. The store lock is
    /// let go, then, when this run stored something and the store is over its limit, the store is
    /// collected if its lock is free right now (DEC-0061 6); when another process holds it, the
    /// collection is skipped and says nothing. It happens after the last task, so no task's
    /// duration counts it.
    pub(super) fn finish(self) -> (Vec<Option<CacheResult>>, Vec<String>) {
        let results = self.results();
        let mut lines = Vec::new();
        let Some(mut on) = self.on else {
            return (results, lines);
        };
        let (store, home, stored) = (on.store.clone(), on.home.clone(), on.stored);
        let counters = on.counters(&results);
        if std::env::var_os("CODEBASE_CACHE_TIMING").is_some() {
            lines.push(format!(
                "codebase: cache timing: keys {} ms, store reads {} ms, restores {} ms\n",
                on.spent.keys.as_millis(),
                on.spent.reads.as_millis(),
                on.spent.restores.as_millis()
            ));
        }
        lines.extend(on.close_stats());
        lines.extend(on.remote.as_ref().and_then(Level::end_line));
        drop(on);
        // The counters of the run (DEC-0061 7), written before the collection so that they are
        // in the store it looks at; a failure to write them is a warning, never the run's.
        if let Err(problem) = store.write_stats(&counters) {
            lines.push(warning(
                codes::UNUSABLE,
                "the counters of the run",
                &problem.what,
                "`cache stats` will not count this run",
            ));
        }
        if stored > 0
            && let Some(line) = collect_if_over(&store, &home)
        {
            lines.push(line);
        }
        (results, lines)
    }

    /// The logs to capture for the attempt that starts, when the task may be stored.
    pub(super) fn logs_for(&mut self, index: usize) -> Option<Arc<Logs>> {
        let on = self.on.as_mut()?;
        on.pending.get(index)?.as_ref()?;
        let slot = on.logs.get_mut(index)?;
        Some(Arc::clone(slot.get_or_insert_with(Arc::default)))
    }

    /// The task at `index` is ready: its key, a lookup, and, on a hit, the restore.
    pub(super) fn restore(&mut self, index: usize) -> Restore {
        let Some(on) = self.on.as_mut() else {
            return Restore::No(Vec::new());
        };
        let (result, restored) = on.restore(index);
        if let Some(slot) = self.results.get_mut(index) {
            *slot = Some(result);
        }
        restored
    }

    /// The task at `index` ended in `state` after `attempts` attempts: a miss that succeeded is
    /// stored. Returns the lines to say.
    pub(super) fn finished(&mut self, index: usize, state: State, attempts: usize) -> Vec<String> {
        let Some(on) = self.on.as_mut() else {
            return Vec::new();
        };
        let (result, lines) = on.finished(index, state, attempts);
        if let (Some(result), Some(slot)) = (result, self.results.get_mut(index)) {
            *slot = Some(result);
        }
        lines
    }
}

impl<'a> On<'a> {
    /// What this run did, as `cache stats` counts it.
    fn counters(&self, results: &[Option<CacheResult>]) -> RunStats {
        let count = |status: CacheStatus| {
            results
                .iter()
                .flatten()
                .filter(|result| result.status == status)
                .count()
        };
        let count = |status: CacheStatus| u64::try_from(count(status)).unwrap_or(u64::MAX);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        RunStats {
            schema: stats::RUN_SCHEMA.to_owned(),
            run: format!(
                "{}-{}-{}",
                now.as_nanos(),
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ),
            time: now.as_secs(),
            worktree: Sum::of(self.root.to_string_lossy().as_bytes()).hex(),
            name: self
                .root
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            hits: count(CacheStatus::Hit),
            misses: count(CacheStatus::Miss),
            uncacheable: count(CacheStatus::Uncacheable),
            bytes_restored: self.restored,
            bytes_stored: self.stored,
        }
    }

    fn id(&self, index: usize) -> String {
        self.ids.get(index).cloned().unwrap_or_default()
    }

    /// The components of the key of `task`, from the files as they are now.
    fn gather(&mut self, task: &PlanTask) -> Result<Gathered, String> {
        if self.tree.is_none() {
            let tree = DiskTree::open_with(&self.root, std::mem::take(&mut self.stats)).map_err(
                |error| {
                    format!(
                        "the files of the repository cannot be listed: {}",
                        error.message
                    )
                },
            )?;
            self.tree = Some(tree);
        }
        let Some(tree) = self.tree.as_ref() else {
            return Err("the files of the repository are not listed".to_owned());
        };
        let workspace = self.workspace;
        let layout = self
            .layout
            .get_or_insert_with(|| Layout::new(workspace, tree.files()));
        let setup = Setup::with_layout(
            self.platform,
            self.contract,
            std::borrow::Cow::Borrowed(&*layout),
            tree,
            self.toolchain,
            &self.inherited,
            self.system,
        );
        Ok(setup.gather(task, &self.keys))
    }

    fn restore(&mut self, index: usize) -> (CacheResult, Restore) {
        let nothing = |result: CacheResult, lines: Vec<String>| (result, Restore::No(lines));
        let Some(position) = index.checked_sub(self.offset) else {
            return nothing(CacheResult::uncacheable(reason::BUILTIN), Vec::new());
        };
        let Some(task) = self.tasks.get(position) else {
            return nothing(CacheResult::uncacheable(reason::BUILTIN), Vec::new());
        };
        let id = self.id(index);
        let started = Instant::now();
        let gathered = match self.gather(task) {
            Ok(gathered) => gathered,
            Err(what) => {
                self.keys.insert(task.id.clone(), None);
                return nothing(CacheResult::uncacheable(&what), Vec::new());
            }
        };
        let components = match gathered.components {
            Some(components) => components,
            None => {
                self.keys.insert(task.id.clone(), None);
                let why = gathered
                    .no_key
                    .map_or_else(|| "it has no key".to_owned(), |n| n.reason);
                let why = self.never.get(index).cloned().flatten().unwrap_or(why);
                return nothing(CacheResult::uncacheable(&why), Vec::new());
            }
        };
        let task_key = key(&components);
        self.spent.keys += started.elapsed();
        self.keys.insert(task.id.clone(), Some(task_key));
        if let Some(why) = self.never.get(index).cloned().flatten() {
            return nothing(CacheResult::uncacheable(&why), Vec::new());
        }
        let Some(outputs) = self.outputs.get(index).and_then(Option::as_ref) else {
            return nothing(CacheResult::uncacheable(reason::BUILTIN), Vec::new());
        };
        if let Some(why) = self.protected(outputs, &components) {
            return nothing(CacheResult::uncacheable(&why), Vec::new());
        }
        let hex = task_key.hex();
        let mut lines = Vec::new();
        let reading = Instant::now();
        let mut found = self.store.find(&task_key);
        let asked = match (&found, self.remote.as_mut()) {
            (Found::Miss | Found::Bad(_), Some(remote)) => {
                remote.pull(&self.store, &task_key, &mut lines)
            }
            _ => false,
        };
        if asked {
            found = self.store.find(&task_key);
        }
        self.spent.reads += reading.elapsed();
        let miss = |mut lines: Vec<String>, this: &mut Self| {
            // Why the key is not the one of the last record of this task here, from the store
            // alone: read for a miss only, so that a hit does not pay for it.
            let why = this.why(index, &task_key, &components);
            if let Some(slot) = this.missed.get_mut(index) {
                *slot = Some(why);
            }
            // The task will run: from the tree a real run starts from, so that what is stored is
            // what the task wrote (the paths the outputs cover are deleted first).
            let cleaned = this
                .outputs
                .get(index)
                .and_then(Option::as_ref)
                .map(|outputs| restore::clean(&this.root, outputs));
            if let Some(Err(refusal)) = cleaned {
                lines.push(warning(
                    codes::UNUSABLE,
                    &this.id(index),
                    &refusal.what(),
                    "the task runs and is not stored",
                ));
                return (
                    CacheResult::miss(&hex, Some(reason::NOT_CLEANED)),
                    Restore::No(lines),
                );
            }
            if let Some(slot) = this.pending.get_mut(index) {
                *slot = Some(Pending {
                    key: task_key,
                    preimage: preimage(&components),
                });
            }
            (CacheResult::miss(&hex, None), Restore::No(lines))
        };
        let record: Box<ActionResult> = match found {
            Found::Miss => return miss(lines, self),
            Found::Bad(problem) => {
                lines.push(warning(problem.code, &id, &problem.what, "the task runs"));
                return miss(lines, self);
            }
            Found::Hit(record) => record,
        };
        let restoring = Instant::now();
        let outcome = restore::plan(&self.store, outputs, &record).and_then(|plan| {
            restore::apply(&self.store, &self.root, outputs, &plan).map(|effect| (plan, effect))
        });
        self.spent.restores += restoring.elapsed();
        match outcome {
            Ok((plan, effect)) => {
                if let Some(slot) = self.effects.get_mut(index) {
                    *slot = Some(effect);
                    self.restoring += 1;
                }
                self.store.touch(&task_key);
                self.restored = self.restored.saturating_add(record_bytes(&record));
                let lines = self.last(index, &task_key).into_iter().collect();
                (
                    CacheResult::hit(&hex),
                    Restore::Hit {
                        stdout: plan.stdout,
                        stderr: plan.stderr,
                        lines,
                    },
                )
            }
            Err(refusal) => {
                let (code, then) = match &refusal {
                    Refusal::Record(_) => {
                        self.store.discard(&task_key, None);
                        (codes::REFUSED, "the record was removed and the task runs")
                    }
                    Refusal::Blob(digest, _) => {
                        self.store.discard(&task_key, Some(digest));
                        (codes::CORRUPT, "the record was removed and the task runs")
                    }
                    Refusal::Tree(_) => (codes::REFUSED, "the task runs"),
                    Refusal::Io(_) => (codes::UNUSABLE, "the task runs"),
                };
                lines.push(warning(
                    code,
                    &id,
                    &format!(
                        "the record of {} was not restored: {}",
                        hex.get(..12).unwrap_or(&hex),
                        refusal.what()
                    ),
                    then,
                ));
                miss(lines, self)
            }
        }
    }

    /// Why the outputs of a task must not be deleted and restored, when they must not: they
    /// cover the whole project, a tracked file, or an input of the task.
    fn protected(&self, outputs: &TaskOutputs, components: &Components) -> Option<String> {
        if outputs.covers_everything() {
            return Some(reason::EVERYTHING.to_owned());
        }
        if let Some(tree) = self.tree.as_ref() {
            let tracked = tree
                .files()
                .iter()
                .find(|path| tree.is_tracked(path) && outputs.covers(path));
            if let Some(path) = tracked {
                return Some(format!(
                    "its outputs cover the tracked file `{}`",
                    codebase_store::escape_control(path)
                ));
            }
        }
        components
            .inputs
            .iter()
            .find(|input| outputs.covers(&input.path))
            .map(|input| {
                format!(
                    "its outputs cover `{}`, an input of the task",
                    codebase_store::escape_control(&input.path)
                )
            })
    }

    /// The name of `last/<worktree and task>`: a digest of the root and the id of the task.
    fn last_name(&self, index: usize) -> Sum {
        Sum::of(
            format!(
                "{}\0{}",
                self.root.display(),
                self.ids.get(index).map_or("", String::as_str)
            )
            .as_bytes(),
        )
    }

    /// Why `components` is not the key of the last record of the task in this worktree: the
    /// first component that differs, from the two preimages. A `last` entry, a record or a
    /// preimage that is missing, forged or unreadable is "no earlier record", never an error.
    fn why(&self, index: usize, task_key: &Sum, components: &Components) -> String {
        let compared = self
            .store
            .read_last(&self.last_name(index))
            .filter(|previous| previous != task_key)
            .and_then(|previous| self.store.preimage_of_key(&previous))
            .and_then(|bytes| decode(&bytes))
            .and_then(|old| first_difference(&old, components));
        compared.map_or_else(
            || NO_EARLIER.to_owned(),
            |sentence| codebase_store::escape_control(&sentence),
        )
    }

    /// `last/<worktree and task>` names the key the task last used.
    /// A warning when it cannot be written (the record is stored all the same).
    fn last(&self, index: usize, task_key: &Sum) -> Option<String> {
        let name = self.last_name(index);
        self.store.write_last(&name, task_key).err().map(|problem| {
            warning(
                problem.code,
                &self.id(index),
                &problem.what,
                "the record is kept",
            )
        })
    }

    /// Lets the tree go, keeping the stat cache and the listing it had for the save at the end.
    fn drop_tree(&mut self) {
        let Some(tree) = self.tree.take() else {
            return;
        };
        self.layout = None;
        let (stats, listed, (trusted, hashed)) = tree.into_parts();
        self.stat_counts = (
            self.stat_counts.0.saturating_add(trusted),
            self.stat_counts.1.saturating_add(hashed),
        );
        self.stats = if self.flags.off {
            StatCache::new()
        } else {
            stats
        };
        self.listed_last = Some(listed);
    }

    /// The run is over: the digests of the files that are no longer listed are dropped, and
    /// the stat cache is saved when something changed in it. It is only a help: a file that
    /// cannot be written is not a problem of the run.
    fn close_stats(&mut self) -> Vec<String> {
        self.drop_tree();
        let mut lines = Vec::new();
        if self.flags.verify {
            lines.push(format!(
                "codebase: test: stat cache: {} trusted, {} read\n",
                self.stat_counts.0, self.stat_counts.1
            ));
        }
        if let (Some(file), Some(listed)) = (self.stats_file.as_deref(), self.listed_last.take()) {
            let listed: std::collections::HashSet<&str> =
                listed.iter().map(String::as_str).collect();
            self.stats.retain(|path| listed.contains(path));
            if self.stats.changed() {
                self.stats.save(file).ok();
            }
        }
        lines
    }

    /// A task ended. Files may have changed, so the next key lists and reads them again, except
    /// after a hit whose restore left the listing as git would give it now (MIS-0067 C2): the
    /// listing is kept, and only what each file was when it was read is forgotten.
    fn finished(
        &mut self,
        index: usize,
        state: State,
        attempts: usize,
    ) -> (Option<CacheResult>, Vec<String>) {
        let effect = self.effects.get_mut(index).and_then(Option::take);
        if effect.is_some() {
            self.restoring = self.restoring.saturating_sub(1);
        }
        let mut said = Vec::new();
        let kept = !self.flags.fresh
            && self.restoring == 0
            && match (effect.as_ref(), self.tree.as_ref()) {
                (Some(effect), Some(tree)) => tree.listed_the_same_after(effect),
                _ => false,
            };
        if kept {
            if let Some(tree) = self.tree.as_ref() {
                tree.forget();
                if self.flags.verify {
                    let id = self.id(index);
                    said.push(format!("codebase: test: listing kept after {id}\n"));
                    let same =
                        DiskTree::open(&self.root).is_ok_and(|fresh| fresh.files() == tree.files());
                    if !same {
                        said.push(format!("codebase: test: listing differs after {id}\n"));
                    }
                }
            }
        } else {
            self.drop_tree();
            if self.flags.verify {
                said.push(format!(
                    "codebase: test: listing made again after {}\n",
                    self.id(index)
                ));
            }
        }
        let (result, mut lines) = self.store_if_pending(index, state, attempts);
        said.append(&mut lines);
        (result, said)
    }

    /// A miss that succeeded is stored.
    fn store_if_pending(
        &mut self,
        index: usize,
        state: State,
        attempts: usize,
    ) -> (Option<CacheResult>, Vec<String>) {
        let Some(pending) = self.pending.get_mut(index).and_then(Option::take) else {
            return (None, Vec::new());
        };
        let hex = pending.key.hex();
        let not_stored = |why: &str| (Some(CacheResult::miss(&hex, Some(why))), Vec::new());
        match state {
            State::Ok if attempts == 1 => {}
            State::Ok | State::Flaky => return not_stored(reason::FLAKY),
            State::Failed => return not_stored(reason::FAILED),
            State::TimedOut => return not_stored(reason::TIMED_OUT),
            State::Interrupted | State::Stopped => return not_stored(reason::INTERRUPTED),
            State::Skipped(_) => return not_stored(reason::NOT_RUN),
        }
        let id = self.id(index);
        let Some(task) = index
            .checked_sub(self.offset)
            .and_then(|position| self.tasks.get(position))
        else {
            return (None, Vec::new());
        };
        // C7: the key from the files as they are after the run is the key from before it.
        let again = match self.gather(task) {
            Ok(gathered) => gathered.components.map(|c| key(&c)),
            Err(_) => None,
        };
        if again != Some(pending.key) {
            return not_stored(reason::INPUT_CHANGED);
        }
        let Some(outputs) = self.outputs.get(index).and_then(Option::as_ref) else {
            return (None, Vec::new());
        };
        let Some((stdout, stderr)) = self
            .logs
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|logs| logs.take())
        else {
            let (result, _) = not_stored(reason::LOG_BOUND);
            return (
                result,
                vec![warning(
                    codes::LIMITS,
                    &id,
                    "a log is over the bound of 64 MiB",
                    "nothing is stored for the task",
                )],
            );
        };
        let stored = capture::capture(
            &self.store,
            &self.root,
            outputs,
            &Limits::record(),
            (&stdout, &stderr),
            &pending.preimage,
        )
        .and_then(|record| {
            self.store
                .put_record(&pending.key, &record)
                .map(|()| record)
                .map_err(|problem| Failure {
                    code: codes::CAPTURE_FAILED,
                    what: problem.what,
                })
        });
        match stored {
            Ok(record) => {
                self.stored = self.stored.saturating_add(record_bytes(&record));
                let mut lines: Vec<String> = self.last(index, &pending.key).into_iter().collect();
                if let Some(remote) = self.remote.as_mut() {
                    remote.push(&self.store, &pending.key, &record, &mut lines);
                }
                (None, lines)
            }
            Err(failure) => {
                let why = if failure.code == codes::LIMITS {
                    format!("its outputs are over the bound: {}", failure.what)
                } else {
                    format!("its outputs could not be captured: {}", failure.what)
                };
                (
                    Some(CacheResult::miss(&hex, Some(&why))),
                    vec![warning(
                        failure.code,
                        &id,
                        &failure.what,
                        "nothing is stored for the task",
                    )],
                )
            }
        }
    }
}

/// The lines of `--summarize`, in the order of the plan: one for each task that missed, was not
/// stored, or is never cached; nothing for a hit. `cache  <id>  miss: <why>[; not stored:
/// <reason>]`, `cache  <id>  not cached: <reason>`. A value is never printed: a variable of
/// `hashed` is named with the change of its digest (DEC-0062 4).
pub(super) fn summarize(ids: &[String], results: &[Option<CacheResult>]) -> String {
    let mut text = String::new();
    for (id, result) in ids.iter().zip(results) {
        let Some(result) = result else { continue };
        let reason = result.reason.as_deref().unwrap_or("it is not cached");
        let what = match result.status {
            CacheStatus::Hit => continue,
            CacheStatus::Miss => {
                let why = result.miss.as_deref().unwrap_or(NO_EARLIER);
                match result.reason.as_deref() {
                    Some(reason) => format!("miss: {why}; not stored: {reason}"),
                    None => format!("miss: {why}"),
                }
            }
            CacheStatus::Off | CacheStatus::Uncacheable => format!("not cached: {reason}"),
        };
        text.push_str(&format!("cache  {id}  {what}\n"));
    }
    text
}

/// The bytes a record restores or stores: its files and its two logs.
fn record_bytes(record: &ActionResult) -> u64 {
    let size = |digest: &Option<codebase_cache::record::Digest>| {
        digest
            .as_ref()
            .and_then(|d| u64::try_from(d.size_bytes).ok())
            .unwrap_or(0)
    };
    record
        .output_files
        .iter()
        .map(|file| size(&file.digest))
        .chain([size(&record.stdout_digest), size(&record.stderr_digest)])
        .fold(0_u64, u64::saturating_add)
}

/// The automatic collection (DEC-0061 6): when the store is over its limit and its lock is free
/// right now, collect it; otherwise do nothing and say nothing. A line only when something was
/// removed.
fn collect_if_over(store: &Store, home: &std::path::Path) -> Option<String> {
    let limit = codebase_broker::Config::load_for_cache(home)
        .ok()
        .and_then(|config| config.cache_max_size())
        .unwrap_or(codebase_cache::store::DEFAULT_MAX_BYTES);
    if store.usage().ok()?.bytes <= limit {
        return None;
    }
    let lock = store.try_lock_exclusive().ok()??;
    let done = store.gc(&lock, limit, std::time::SystemTime::now()).ok()?;
    (done.records + done.blobs > 0).then(|| {
        format!(
            "codebase: the task cache was over its limit and was collected: {} record(s), {} blob(s), {} byte(s) removed (docs/cache.md)\n",
            done.records, done.blobs, done.bytes
        )
    })
}
