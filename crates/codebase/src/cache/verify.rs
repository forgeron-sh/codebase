//! `codebase cache verify [--sample <n>] [<target>...] [--fix]` (MIS-0056 J4, `design/06` §15
//! C6): re-runs a sample of the tasks that have a key and a record, without using the cache,
//! and compares the output tree and the exit status with the record.
//!
//! Each task is re-run by `codebase run <task> --cache --cache-home <empty home>` in a copy of
//! the working tree (`.git` and all, a link copied as a link and never followed, the store left
//! out; a link whose target is absolute and inside the working tree points at the same path in
//! the copy, and a task is not re-run when a link of the copy resolves outside it), under a
//! private temporary directory that holds the copy, the empty store and the logs of
//! the re-run. The run of the copy captures what the task made with the same code that made the
//! record, so the two records are compared by [`first_difference`]. The user's working tree, its
//! `.git` and its store are only read: the one write is the removal of a record proven wrong,
//! with `--fix`, and only a record that is still the one that was compared.
//!
//! The store lock is held shared while the records are read and while `--fix` removes, never
//! while a task re-runs, so that a collection is not kept waiting by a long verification. The
//! copy is removed when a verification ends, and on Ctrl-C, SIGTERM or SIGHUP: the handler stops
//! the re-run, and the thread that waits for it removes the copy before the command ends.
//!
//! Exit codes: 0 every task verified is reproducible, or there was nothing to verify; 1 a task is
//! not reproducible (CBK-0611); 2 a usage error, or the contract is invalid; 4 the environment
//! (no store that can be used, no `git`, a plan that cannot be made); 130 interrupted.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use codebase_cache::key::Sum;
use codebase_cache::record::ActionResult;
use codebase_cache::store::{Found, Options, Problem, Store, codes};
use codebase_cache::verify::first_difference;
use serde_json::Value;

use super::command::{home, problem_line};
use crate::workspace::EXIT_ENVIRONMENT;

/// How long `--fix` waits for the store lock.
const LOCK_WAIT: Duration = Duration::from_secs(600);

/// After this long it says that it waits.
const LOCK_NOTICE_AFTER: Duration = Duration::from_secs(2);

/// The exit of a command that Ctrl-C ended.
const EXIT_INTERRUPTED: u8 = 130;

/// How long a re-run that was told to stop has before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(30);

/// Set by the handler of Ctrl-C, SIGTERM and SIGHUP.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// The process id of the re-run in progress, 0 when there is none.
static CHILD: AtomicU32 = AtomicU32::new(0);

/// What `cache verify` was given.
pub(crate) struct VerifyOptions {
    /// `--sample <n>`.
    pub(crate) sample: usize,
    /// The targets; none is the whole plan.
    pub(crate) targets: Vec<String>,
    /// `--fix`.
    pub(crate) fix: bool,
}

/// `codebase cache verify`.
pub(crate) fn verify(options: &VerifyOptions) -> ExitCode {
    match check(options) {
        Ok(code) | Err(code) => code,
    }
}

/// A task with a key and a record that can be used.
struct Candidate {
    id: String,
    key: Sum,
    record: ActionResult,
}

/// What a re-run came to.
enum Outcome {
    /// The outputs and the exit status are the record's.
    Same,
    /// They are not (CBK-0611): the first difference.
    Different(String),
    /// The task could not be re-run (CBK-0612): why.
    NotRun(String),
}

/// The verification was interrupted.
struct Interrupted;

fn shown(text: &str) -> String {
    codebase_store::escape_control(text)
}

fn short(key: &Sum) -> String {
    key.hex().chars().take(12).collect()
}

fn check(options: &VerifyOptions) -> Result<ExitCode, ExitCode> {
    let home = home()?;
    let unusable = |problem: Problem| {
        crate::print::stderr(&problem_line(&problem));
        ExitCode::from(EXIT_ENVIRONMENT)
    };
    let store = Store::new(&home, Options::default()).map_err(unusable)?;
    if !store.exists().map_err(unusable)? {
        crate::print::stdout(&format!(
            "there is no task cache at `{}`: nothing to verify\n",
            shown(&store.root().to_string_lossy())
        ));
        return Ok(ExitCode::SUCCESS);
    }
    let named = if options.targets.is_empty() {
        all_tasks()?
    } else {
        options.targets.clone()
    };
    if named.is_empty() {
        crate::print::stdout("the contract names no task: nothing to verify\n");
        return Ok(ExitCode::SUCCESS);
    }
    let targets: Vec<&str> = named.iter().map(String::as_str).collect();
    let keys = crate::explain::task_keys(&targets)?;
    let (mut candidates, skipped) = {
        let _lock = lock(&store).map_err(unusable)?;
        candidates(&store, keys)
    };
    for line in &skipped {
        crate::print::stdout(line);
    }
    if candidates.is_empty() {
        crate::print::stdout(
            "no task has a key and a record that can be used: nothing to verify\n",
        );
        return Ok(ExitCode::SUCCESS);
    }
    // A fixed order, so that a verification is repeatable: by key.
    candidates.sort_by_key(|candidate| candidate.key);
    let total = candidates.len();
    candidates.truncate(options.sample);

    let root = fs::canonicalize(std::env::current_dir().map_err(|error| {
        crate::print::stderr(&format!(
            "error: the current directory is unknown: {error}\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?)
    .map_err(|error| {
        crate::print::stderr(&format!(
            "error: the current directory is unknown: {error}\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let exe = std::env::current_exe().map_err(|error| {
        crate::print::stderr(&format!("error: this program cannot be found: {error}\n"));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    ctrlc::set_handler(stop).map_err(|error| {
        crate::print::stderr(&format!(
            "error: the Ctrl-C handler cannot be installed: {error}; nothing is re-run, since it could not be stopped\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let store_root = fs::canonicalize(store.root()).unwrap_or_else(|_| store.root().to_path_buf());

    let (mut same, mut different, mut not_run) = (0_usize, 0_usize, 0_usize);
    let mut wrong: Vec<&Candidate> = Vec::new();
    let mut interrupted = false;
    for candidate in &candidates {
        let label = format!("{}  {}", shown(&candidate.id), short(&candidate.key));
        match rerun(&exe, &root, &store_root, candidate) {
            Err(Interrupted) => {
                interrupted = true;
                break;
            }
            Ok(Outcome::Same) => {
                same += 1;
                crate::print::stdout(&format!("reproducible      {label}\n"));
            }
            Ok(Outcome::Different(what)) => {
                different += 1;
                wrong.push(candidate);
                crate::print::stdout(&format!(
                    "NOT REPRODUCIBLE  {label}: error[{}]: {}\n",
                    codes::NOT_REPRODUCIBLE,
                    shown(&what)
                ));
            }
            Ok(Outcome::NotRun(what)) => {
                not_run += 1;
                crate::print::stdout(&format!(
                    "not re-run        {label}: warning[{}]: {}\n",
                    codes::NOT_RERUN,
                    shown(&what)
                ));
            }
        }
    }
    if interrupted {
        crate::print::stderr(
            "codebase: cache verify was interrupted; the copy of the working tree was removed\n",
        );
        return Ok(ExitCode::from(EXIT_INTERRUPTED));
    }
    crate::print::stdout(&format!(
        "verified {} of {} tasks with a record: {same} reproducible, {different} not reproducible, {not_run} not re-run\n",
        candidates.len(),
        total
    ));
    if options.fix && !wrong.is_empty() {
        remove_wrong(&store, &wrong).map_err(unusable)?;
    }
    Ok(if different > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// The whole plan, when no target is given: every name of a task the contract defines, at the top
/// or in a project, as a target (a name selects the task in every project that has it).
fn all_tasks() -> Result<Vec<String>, ExitCode> {
    let loaded = crate::tool_common::load_contract()?;
    let mut names: Vec<String> = loaded.merged.tasks.keys().cloned().collect();
    for project in loaded.merged.project.values() {
        names.extend(project.tasks.keys().cloned());
    }
    names.sort();
    names.dedup();
    Ok(names)
}

fn lock(store: &Store) -> Result<codebase_cache::store::Lock, Problem> {
    store.lock_shared_noticing(LOCK_WAIT, LOCK_NOTICE_AFTER, &mut || {
        crate::print::stderr(
            "codebase: waiting for the task cache store (a collection holds it; up to 10 minutes)\n",
        );
    })
}

/// The tasks that have a key and a record that can be used, and the lines for those whose record
/// cannot be (never removed here: the collection does it).
fn candidates(store: &Store, keys: Vec<(String, Option<Sum>)>) -> (Vec<Candidate>, Vec<String>) {
    let mut found = Vec::new();
    let mut lines = Vec::new();
    for (id, key) in keys {
        let Some(key) = key else {
            continue;
        };
        match store.peek(&key) {
            Found::Hit(record) => found.push(Candidate {
                id,
                key,
                record: *record,
            }),
            Found::Miss => {}
            Found::Bad(problem) => lines.push(format!(
                "skipped           {}  {}: warning[{}]: the record cannot be used ({}); `codebase cache gc` removes it\n",
                shown(&id),
                short(&key),
                problem.code,
                shown(&problem.what)
            )),
        }
    }
    (found, lines)
}

/// `--fix`: removes the records proven wrong, each only when it is still what was compared.
fn remove_wrong(store: &Store, wrong: &[&Candidate]) -> Result<(), Problem> {
    let _lock = lock(store)?;
    for candidate in wrong {
        let label = shown(&candidate.id);
        match store.peek(&candidate.key) {
            Found::Hit(now) if *now == candidate.record => {
                store.discard(&candidate.key, None);
                crate::print::stdout(&format!("removed the record of {label}\n"));
            }
            Found::Hit(_) => crate::print::stdout(&format!(
                "kept the record of {label}: it changed while it was verified\n"
            )),
            Found::Miss | Found::Bad(_) => {}
        }
    }
    Ok(())
}

/// The handler of Ctrl-C, SIGTERM and SIGHUP: says so, and asks the re-run to stop. It removes
/// nothing: the thread that waits for the re-run does, as it ends.
fn stop() {
    INTERRUPTED.store(true, Ordering::SeqCst);
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process};
        let pid = CHILD.load(Ordering::SeqCst);
        if let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) {
            kill_process(pid, Signal::TERM).ok();
        }
    }
}

fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// A private temporary directory: the copy of the working tree, the empty home of the store of
/// the re-run, and its logs. Removed when it is dropped.
struct Scratch {
    base: PathBuf,
    work: PathBuf,
    home: PathBuf,
}

impl Scratch {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let base = std::env::temp_dir().join(format!(
            "codebase-verify-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        private_dir(&base)?;
        let scratch = Self {
            work: base.join("work"),
            home: base.join("home"),
            base,
        };
        private_dir(&scratch.home)?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove_tree(&self.base);
    }
}

fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Removes a tree we made, whatever modes the copy kept: directories are made writable first.
/// Links are removed as links, never followed.
fn remove_tree(path: &Path) {
    fn writable(path: &Path) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if !meta.is_dir() {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).ok();
        }
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                writable(&entry.path());
            }
        }
    }
    writable(path);
    fs::remove_dir_all(path).ok();
}

/// Where the copy is made, and how its links are written (MIS-0058 C1, NB-0107 N1).
struct Copying<'a> {
    /// The working tree, canonical.
    root: &'a Path,
    /// The copy of the working tree, canonical: a link whose target is absolute and inside
    /// `root` points at the same path under it.
    copy: &'a Path,
    /// The paths left out (the store, the scratch directory).
    skip: &'a [&'a Path],
    /// Every link of the copy, as it was made, to be checked once the copy is complete.
    links: Vec<PathBuf>,
}

/// Copies `from` to `to`: files with their modes, directories, links as links (never followed),
/// and nothing else (no socket, no device). Leaves out every path of `skip`. A link whose target
/// is absolute and inside the working tree is written to point at the same path in the copy;
/// any other target is written as it is, and [`leaving_link`] then refuses the copy if a link
/// resolves outside it. Stops at once when the verification is interrupted.
fn copy_tree(from: &Path, to: &Path, copying: &mut Copying<'_>) -> io::Result<()> {
    if interrupted() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "interrupted"));
    }
    let meta = fs::symlink_metadata(from)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        builder.mode(meta.permissions().mode() | 0o700);
    }
    builder.create(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if copying.skip.iter().any(|skipped| path == *skipped) {
            continue;
        }
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&path, &target, copying)?;
        } else if kind.is_symlink() {
            #[cfg(unix)]
            {
                let points = in_copy(&fs::read_link(&path)?, copying.root, copying.copy);
                std::os::unix::fs::symlink(points, &target)?;
                copying.links.push(target);
            }
            #[cfg(not(unix))]
            return Err(io::Error::other(format!(
                "`{}` is a link, and links are not copied on this system",
                path.display()
            )));
        } else if kind.is_file() {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// The target a link of the copy gets: an absolute target inside `root` becomes the same path
/// under `copy`; a relative target, or an absolute one outside `root`, is kept as it is. The
/// target is inside `root` when it starts with it, or when its longest part that exists resolves
/// under it (a target written through another spelling of the root, as `/var` for
/// `/private/var`).
#[cfg(unix)]
fn in_copy(target: &Path, root: &Path, copy: &Path) -> PathBuf {
    if !target.is_absolute() {
        return target.to_path_buf();
    }
    if let Ok(rest) = target.strip_prefix(root) {
        return under(copy, rest);
    }
    for part in target.ancestors() {
        let Ok(real) = fs::canonicalize(part) else {
            continue;
        };
        return match (real.strip_prefix(root), target.strip_prefix(part)) {
            (Ok(inside), Ok(rest)) => under(copy, &inside.join(rest)),
            _ => target.to_path_buf(),
        };
    }
    target.to_path_buf()
}

/// `copy` joined with `rest`, with no trailing separator: joining an empty part adds one, and
/// a link to `file/` cannot be opened (review B1 of MIS-0058). A directory target is written
/// the same way, without it.
#[cfg(unix)]
fn under(copy: &Path, rest: &Path) -> PathBuf {
    copy.join(rest).components().collect()
}

/// One step of a path being resolved.
#[cfg(unix)]
enum Step {
    Root,
    Up,
    Name(std::ffi::OsString),
}

#[cfg(unix)]
fn steps(path: &Path) -> Vec<Step> {
    use std::path::Component;
    path.components()
        .filter_map(|part| match part {
            Component::RootDir | Component::Prefix(_) => Some(Step::Root),
            Component::ParentDir => Some(Step::Up),
            Component::Normal(name) => Some(Step::Name(name.to_os_string())),
            Component::CurDir => None,
        })
        .collect()
}

/// Where the kernel would land opening `path` (absolute), following every link on the way as it
/// does, a `..` after a link going up from where the link led. The parts that do not exist are
/// taken as written. `None` when there are too many links (a loop: nothing can be written
/// through it).
#[cfg(unix)]
fn resolve(path: &Path) -> Option<PathBuf> {
    const MAX_LINKS: usize = 40;
    let mut todo: std::collections::VecDeque<Step> = steps(path).into();
    let mut done = PathBuf::from("/");
    let mut links = 0_usize;
    while let Some(step) = todo.pop_front() {
        match step {
            Step::Root => done = PathBuf::from("/"),
            Step::Up => {
                done.pop();
            }
            Step::Name(name) => {
                let next = done.join(&name);
                let is_link = fs::symlink_metadata(&next).is_ok_and(|m| m.file_type().is_symlink());
                if is_link {
                    links += 1;
                    if links > MAX_LINKS {
                        return None;
                    }
                    let Ok(target) = fs::read_link(&next) else {
                        return None;
                    };
                    for step in steps(&target).into_iter().rev() {
                        todo.push_front(step);
                    }
                } else {
                    done = next;
                }
            }
        }
    }
    Some(done)
}

/// The first link of the copy that resolves outside it, with its target as written: a re-run
/// could write through it outside the copy, into the working tree or anywhere.
#[cfg(unix)]
fn leaving_link(copy: &Path, links: &[PathBuf]) -> Option<(String, String)> {
    links.iter().find_map(|link| {
        let lands = resolve(link)?;
        if lands.starts_with(copy) {
            return None;
        }
        let name = link
            .strip_prefix(copy)
            .unwrap_or(link)
            .to_string_lossy()
            .into_owned();
        let target = fs::read_link(link)
            .map(|t| t.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some((name, target))
    })
}

/// Re-runs one task in a copy, against an empty store of its own, and compares.
fn rerun(
    exe: &Path,
    root: &Path,
    store_root: &Path,
    candidate: &Candidate,
) -> Result<Outcome, Interrupted> {
    if interrupted() {
        return Err(Interrupted);
    }
    let scratch = match Scratch::new() {
        Ok(scratch) => scratch,
        Err(error) => {
            return Ok(Outcome::NotRun(format!(
                "a temporary directory cannot be made: {error}"
            )));
        }
    };
    let base = fs::canonicalize(&scratch.base).unwrap_or_else(|_| scratch.base.clone());
    let copy = base.join("work");
    let skip = [store_root, base.as_path()];
    let mut copying = Copying {
        root,
        copy: &copy,
        skip: &skip,
        links: Vec::new(),
    };
    if let Err(error) = copy_tree(root, &scratch.work, &mut copying) {
        return if error.kind() == io::ErrorKind::Interrupted {
            Err(Interrupted)
        } else {
            Ok(Outcome::NotRun(format!(
                "the working tree cannot be copied: {error}"
            )))
        };
    }
    #[cfg(unix)]
    if let Some((link, target)) = leaving_link(&copy, &copying.links) {
        return Ok(Outcome::NotRun(format!(
            "the link `{link}` points outside the repository (`{target}`): a re-run could write through it there, so the task is not verifiable and was not re-run"
        )));
    }
    let json = scratch.base.join("run.json");
    let logs = scratch.base.join("stderr.txt");
    let started = File::create(scratch.base.join("stdout.txt"))
        .and_then(|out| File::create(&logs).map(|err| (out, err)))
        .and_then(|(out, err)| {
            Command::new(exe)
                .args([
                    "run",
                    &candidate.id,
                    "--jobs",
                    "1",
                    "--cache",
                    "--cache-home",
                ])
                .arg(&scratch.home)
                .arg("--json")
                .arg(&json)
                .current_dir(&scratch.work)
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(err)
                .spawn()
        });
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            return Ok(Outcome::NotRun(format!(
                "the task cannot be re-run: {error}"
            )));
        }
    };
    CHILD.store(child.id(), Ordering::SeqCst);
    let mut stopping: Option<Instant> = None;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(error) => break Err(error),
        }
        if interrupted() {
            let since = *stopping.get_or_insert_with(Instant::now);
            if since.elapsed() > STOP_GRACE {
                child.kill().ok();
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    CHILD.store(0, Ordering::SeqCst);
    if interrupted() {
        return Err(Interrupted);
    }
    if let Err(error) = status {
        return Ok(Outcome::NotRun(format!(
            "the re-run cannot be waited for: {error}"
        )));
    }
    Ok(compare(&scratch, candidate, &json, &logs))
}

/// What the re-run made, against the record.
fn compare(scratch: &Scratch, candidate: &Candidate, json: &Path, logs: &Path) -> Outcome {
    let document: Option<Value> = fs::read_to_string(json)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let task = document
        .as_ref()
        .and_then(|document| document.get("tasks"))
        .and_then(Value::as_array)
        .and_then(|tasks| {
            tasks
                .iter()
                .find(|t| t.get("id").and_then(Value::as_str) == Some(candidate.id.as_str()))
        });
    let Some(task) = task else {
        let why = fs::read_to_string(logs)
            .ok()
            .and_then(|text| {
                text.lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "it printed nothing".to_owned());
        return Outcome::NotRun(format!(
            "the run of the copy did not report the task: {why}"
        ));
    };
    let state = task.get("state").and_then(Value::as_str).unwrap_or("");
    let end = task
        .pointer("/ends")
        .and_then(Value::as_array)
        .and_then(|ends| ends.last())
        .and_then(|last| last.get("end"));
    match state {
        "ok" | "flaky" => {}
        "failed" => {
            let how = match end.and_then(|end| end.get("kind")).and_then(Value::as_str) {
                Some("exit") => format!(
                    "exit status {}",
                    end.and_then(|e| e.get("code"))
                        .and_then(Value::as_i64)
                        .unwrap_or(-1)
                ),
                Some("signal") => format!(
                    "signal {}",
                    end.and_then(|e| e.get("signal"))
                        .and_then(Value::as_i64)
                        .unwrap_or(-1)
                ),
                _ => "a failure".to_owned(),
            };
            return Outcome::Different(format!(
                "the task ended with {how} when it was run again; its record is of a run that succeeded (exit status 0)"
            ));
        }
        "timed_out" => {
            return Outcome::Different(
                "the task timed out when it was run again; its record is of a run that succeeded"
                    .to_owned(),
            );
        }
        _ => {
            return Outcome::NotRun(format!(
                "the task did not run in the copy (state {state}): a task it needs failed or the run was stopped"
            ));
        }
    }
    let cache = task.get("cache");
    let key = cache.and_then(|c| c.get("key")).and_then(Value::as_str);
    if key != Some(candidate.key.hex().as_str()) {
        return Outcome::NotRun(format!(
            "the key of the task in the copy is {} and not {}: something it needs is not the same there (a needed task that is not reproducible changes it)",
            key.map_or_else(|| "none".to_owned(), |k| k.chars().take(12).collect()),
            short(&candidate.key)
        ));
    }
    let own = match Store::new(&scratch.home, Options::default()) {
        Ok(store) => store,
        Err(problem) => return Outcome::NotRun(problem.what),
    };
    match own.peek(&candidate.key) {
        Found::Hit(rerun) => {
            first_difference(&candidate.record, &rerun).map_or(Outcome::Same, Outcome::Different)
        }
        Found::Miss => {
            let reason = cache
                .and_then(|c| c.get("reason"))
                .and_then(Value::as_str)
                .unwrap_or("no reason given");
            Outcome::NotRun(format!("the re-run stored no record: {reason}"))
        }
        Found::Bad(problem) => Outcome::NotRun(problem.what),
    }
}

#[cfg(test)]
mod tests {
    use super::{Copying, copy_tree, remove_tree};
    use std::error::Error;
    use std::fs;

    #[test]
    fn the_copy_leaves_the_skipped_paths_out_and_keeps_links_as_links() -> Result<(), Box<dyn Error>>
    {
        let base = std::env::temp_dir().join(format!("cbv-unit-{}", std::process::id()));
        fs::remove_dir_all(&base).ok();
        let from = base.join("from");
        fs::create_dir_all(from.join("store/cas"))?;
        fs::create_dir_all(from.join("src"))?;
        fs::write(from.join("store/cas/blob"), "secret")?;
        fs::write(from.join("src/a.txt"), "a")?;
        #[cfg(unix)]
        {
            let outside = base.join("outside");
            fs::create_dir_all(&outside)?;
            fs::write(outside.join("canary"), "alive")?;
            std::os::unix::fs::symlink(&outside, from.join("to-outside"))?;
            std::os::unix::fs::symlink(".", from.join("loop"))?;
            std::os::unix::fs::symlink(from.join("src"), from.join("to-src"))?;
        }
        let to = base.join("to");
        let store = from.join("store");
        let skip = [store.as_path()];
        let mut copying = Copying {
            root: &from,
            copy: &to,
            skip: &skip,
            links: Vec::new(),
        };
        copy_tree(&from, &to, &mut copying)?;
        assert!(to.join("src/a.txt").exists());
        assert!(!to.join("store").exists(), "the store was copied");
        #[cfg(unix)]
        {
            let link = fs::symlink_metadata(to.join("to-outside"))?;
            assert!(link.file_type().is_symlink(), "a link was followed");
            assert_eq!(fs::read_link(to.join("to-outside"))?, base.join("outside"));
            assert!(
                fs::symlink_metadata(to.join("loop"))?
                    .file_type()
                    .is_symlink()
            );
            // An absolute link inside the root points into the copy.
            assert_eq!(fs::read_link(to.join("to-src"))?, to.join("src"));
            assert_eq!(copying.links.len(), 3);
            let leaving = super::leaving_link(&to, &copying.links);
            assert_eq!(leaving.map(|(name, _)| name), Some("to-outside".to_owned()));
        }
        remove_tree(&base.join("to"));
        assert!(!to.exists());
        #[cfg(unix)]
        assert_eq!(fs::read_to_string(base.join("outside/canary"))?, "alive");
        remove_tree(&base);
        Ok(())
    }

    /// The resolution follows links as the kernel does: a `..` after a link goes up from where
    /// the link led, a dangling link is taken as written, a loop is `None`.
    #[cfg(unix)]
    #[test]
    fn a_path_is_resolved_through_its_links_as_the_kernel_does() -> Result<(), Box<dyn Error>> {
        use super::resolve;
        use std::os::unix::fs::symlink;
        let base = fs::canonicalize(std::env::temp_dir())?
            .join(format!("cbv-resolve-{}", std::process::id()));
        fs::remove_dir_all(&base).ok();
        let copy = base.join("copy");
        fs::create_dir_all(copy.join("a/b/c"))?;
        fs::create_dir_all(base.join("out"))?;
        symlink("a/b/c", copy.join("deep"))?;
        symlink("deep/../../../..", copy.join("up"))?;
        symlink("../out", copy.join("rel-out"))?;
        symlink("missing/x", copy.join("dangling"))?;
        symlink("self", copy.join("self"))?;
        symlink(base.join("out"), copy.join("abs-out"))?;
        symlink(copy.join("a"), copy.join("abs-in"))?;
        symlink("abs-out", copy.join("chain"))?;
        assert_eq!(resolve(&copy.join("deep")), Some(copy.join("a/b/c")));
        assert_eq!(resolve(&copy.join("up")), Some(base.clone()));
        assert_eq!(resolve(&copy.join("rel-out")), Some(base.join("out")));
        assert_eq!(
            resolve(&copy.join("dangling")),
            Some(copy.join("missing/x"))
        );
        assert_eq!(resolve(&copy.join("self")), None);
        assert_eq!(resolve(&copy.join("abs-out")), Some(base.join("out")));
        assert_eq!(resolve(&copy.join("abs-in")), Some(copy.join("a")));
        assert_eq!(resolve(&copy.join("chain")), Some(base.join("out")));
        let links: Vec<_> = ["deep", "dangling", "self", "abs-in"]
            .iter()
            .map(|name| copy.join(name))
            .collect();
        assert_eq!(super::leaving_link(&copy, &links), None);
        for leaves in ["up", "rel-out", "abs-out", "chain"] {
            assert!(
                super::leaving_link(&copy, &[copy.join(leaves)]).is_some(),
                "{leaves}"
            );
        }
        remove_tree(&base);
        Ok(())
    }

    /// An absolute target inside the root, written through another spelling of the root (a
    /// link to it), points into the copy too.
    #[cfg(unix)]
    #[test]
    fn an_absolute_target_through_another_spelling_of_the_root_points_into_the_copy()
    -> Result<(), Box<dyn Error>> {
        use super::in_copy;
        let base = fs::canonicalize(std::env::temp_dir())?
            .join(format!("cbv-spelling-{}", std::process::id()));
        fs::remove_dir_all(&base).ok();
        let root = base.join("root");
        fs::create_dir_all(root.join("shared"))?;
        std::os::unix::fs::symlink(&root, base.join("alias"))?;
        let copy = base.join("copy");
        assert_eq!(
            in_copy(&root.join("shared"), &root, &copy),
            copy.join("shared")
        );
        assert_eq!(
            in_copy(&base.join("alias/shared/new"), &root, &copy),
            copy.join("shared/new")
        );
        // A file and a directory that exist, through the alias: the same path in the copy, with
        // no trailing separator (a `file/` cannot be opened). Compared as strings, since paths
        // compare equal with or without it.
        fs::write(root.join("shared/file.txt"), "x")?;
        assert_eq!(
            in_copy(&base.join("alias/shared/file.txt"), &root, &copy).as_os_str(),
            copy.join("shared/file.txt").as_os_str()
        );
        assert_eq!(
            in_copy(&base.join("alias/shared"), &root, &copy).as_os_str(),
            copy.join("shared").as_os_str()
        );
        for whole in [base.join("alias"), root.clone()] {
            assert_eq!(in_copy(&whole, &root, &copy).as_os_str(), copy.as_os_str());
        }
        assert_eq!(
            in_copy(&base.join("elsewhere"), &root, &copy),
            base.join("elsewhere")
        );
        assert_eq!(
            in_copy(std::path::Path::new("../x"), &root, &copy),
            std::path::Path::new("../x")
        );
        remove_tree(&base);
        Ok(())
    }
}
