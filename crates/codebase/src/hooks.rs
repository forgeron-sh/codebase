//! `codebase hook run <event>`, the built-in steps of a git hook, and `codebase hooks install |
//! uninstall | status`, the dispatcher that calls it (MIS-0090, DEC-0067, DEC-0068,
//! `docs/hooks.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use codebase_contract::{
    HookEntry, HookEvent, HookStep, OnMissing, StepEntry, StepTable, hook_entries, hook_on_missing,
};
use codebase_vcs::{GitErrorKind, HooksLocation, hooks_location};
use serde_json::{Value, json};

use crate::check::{self, Format};
use crate::workspace::{EXIT_ENVIRONMENT, say};

/// Exit status of a hook event that is not served, or a missing argument.
const EXIT_USAGE: u8 = 2;

/// What `codebase hook run` was given besides the event and the arguments git passes.
#[derive(Default)]
pub(crate) struct RunOptions {
    /// `--no-cache` (`Some(false)`), as for `codebase run`.
    pub(crate) cache: Option<bool>,
    /// `--json FILE`: the run of the steps as a `codebase-run/1` document.
    pub(crate) json: Option<PathBuf>,
}

/// `codebase hook run EVENT [ARGS...]`. The steps of the event run in the order written: the
/// built-in steps as `codebase check --staged` and `codebase commit-msg FILE` do, and the
/// steps that are tasks and workflows through the planner, the scheduler, the cache and the
/// report of `codebase run`, in one run for each stretch of them. The contract is loaded once
/// and handed down. The exit code is the first that is not 0.
pub(crate) fn run(event: &str, args: &[String], options: &RunOptions) -> ExitCode {
    let Some(event) = HookEvent::of(event) else {
        let served: Vec<&str> = HookEvent::ALL.iter().map(|e| e.name()).collect();
        let why = if event == "pre-push" {
            "`pre-push` is not served yet (MIS-0095)".to_owned()
        } else {
            format!("`{event}` is not a git hook that codebase runs")
        };
        eprintln!(
            "error: {why}\n   = fix: `codebase hook run` serves {}",
            served.join(" and ")
        );
        return ExitCode::from(EXIT_USAGE);
    };
    // The steps are read before anything runs: a contract error stops the hook (exit 2).
    let now = match check::clock(None) {
        Ok(now) => now,
        Err(code) => return code,
    };
    let (text, loaded) = match check::load_everything(now) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let contract = loaded.contract.clone();
    let fragments: Vec<crate::extends::Fragment> = loaded
        .fragments
        .iter()
        .map(|fragment| crate::extends::Fragment {
            layer: fragment.layer.clone(),
            path: fragment.path.clone(),
            text: fragment.text.clone(),
        })
        .collect();
    let problems = hook_diagnostics(&contract);
    if !problems.is_empty() {
        return crate::workspace::fail(
            codebase_model::CONTRACT_FILE,
            &text,
            &problems,
            crate::workspace::EXIT_CONTRACT,
        );
    }
    let entries = hook_entries(contract.hooks.as_ref(), event);
    let message_file = args.first();
    if entries
        .iter()
        .any(|entry| matches!(entry, HookEntry::Builtin(HookStep::CommitMsg)))
        && message_file.is_none()
    {
        eprintln!(
            "error: `codebase hook run {}` needs the file of the commit message\n   = fix: git passes it to the hook; by hand, run `codebase hook run {} FILE`",
            event.name(),
            event.name()
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let strict_index = contract
        .hooks
        .as_ref()
        .is_some_and(|hooks| hooks.spec(event).strict_index());
    let mut result = ExitCode::SUCCESS;
    let mut note = |code: ExitCode| {
        if result == ExitCode::SUCCESS {
            result = code;
        }
    };
    let mut position = 0;
    let mut index = 0;
    let fragments = Arc::new(fragments);
    while let Some(entry) = entries.get(index) {
        match entry {
            HookEntry::Builtin(step) => {
                index += 1;
                note(match step {
                    HookStep::Check => check::run_with(
                        &check::Options {
                            strict: false,
                            staged: true,
                            format: Format::Text,
                            delegates: false,
                            today: None,
                        },
                        now,
                        &loaded,
                        &text,
                    ),
                    HookStep::CommitMsg => check::commit_message_with(
                        message_file.map_or("", String::as_str),
                        Format::Text,
                        now,
                        &loaded,
                        &text,
                    ),
                });
            }
            HookEntry::Step(_) => {
                let mut stretch = Vec::new();
                while let Some(HookEntry::Step(step)) = entries.get(index) {
                    stretch.push(step.clone());
                    index += 1;
                }
                position += 1;
                let code = run_stretch(
                    event,
                    position,
                    &stretch,
                    contract.clone(),
                    &text,
                    Arc::clone(&fragments),
                    strict_index,
                    options,
                );
                note(code);
            }
        }
    }
    result
}

/// The problems of the steps of a hook that only the merged contract shows, as diagnostics.
fn hook_diagnostics(contract: &codebase_contract::Contract) -> Vec<codebase_contract::Diagnostic> {
    codebase_contract::hook_problems(contract, true)
        .into_iter()
        .map(|problem| {
            codebase_contract::Diagnostic::new(
                problem.code,
                problem.what,
                &problem.why,
                problem.fix,
                None,
            )
        })
        .collect()
}

/// The `scope` of a step of a hook, and what is done with the files it fixed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// The staged files of each project, on a snapshot of the index.
    Staged,
    /// The projects with a staged file, whole, on the working tree (the default).
    Project,
    /// Every project the step selects, whole, on the working tree.
    All,
}

#[derive(Clone, Copy)]
struct StepMode {
    scope: Scope,
    restage: bool,
}

/// A step of a hook as the planner reads it, and the mode the hook gives it.
fn graph_steps(
    contract: &codebase_contract::Contract,
    entries: &[StepEntry],
) -> (Vec<StepEntry>, BTreeMap<String, StepMode>) {
    let mut out: Vec<StepEntry> = Vec::new();
    let mut modes = BTreeMap::new();
    // The ids a workflow step stands for, so that a step that needs it needs all of them.
    let mut expanded: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mode_of = |entry: &StepEntry| match entry {
        StepEntry::Text(_) => StepMode {
            scope: Scope::Project,
            restage: false,
        },
        StepEntry::Table(table) => StepMode {
            scope: match table.scope.as_deref() {
                Some("staged") => Scope::Staged,
                Some("all") => Scope::All,
                _ => Scope::Project,
            },
            restage: table.fix.as_deref() == Some("restage"),
        },
    };
    for entry in entries {
        let mode = mode_of(entry);
        let targets = entry.targets();
        let workflow = match targets.as_slice() {
            [one]
                if contract.workflows.contains_key(*one) && !contract.tasks.contains_key(*one) =>
            {
                contract.workflows.get(*one)
            }
            _ => None,
        };
        let Some(workflow) = workflow else {
            let table = match entry {
                StepEntry::Text(text) => StepTable {
                    id: text.clone(),
                    ..StepTable::default()
                },
                StepEntry::Table(table) => table.clone(),
            };
            let needs: Vec<String> = table
                .needs
                .iter()
                .flat_map(|need| {
                    expanded
                        .get(need)
                        .cloned()
                        .unwrap_or_else(|| vec![need.clone()])
                })
                .collect();
            modes.insert(table.id.clone(), mode);
            out.push(StepEntry::Table(StepTable { needs, ..table }));
            continue;
        };
        // A workflow: its steps, each id prefixed by the step's, in the planner's graph.
        let (prefix, outer_needs, outer_when) = match entry {
            StepEntry::Text(text) => (text.clone(), Vec::new(), None),
            StepEntry::Table(table) => (table.id.clone(), table.needs.clone(), table.when.clone()),
        };
        let outer: Vec<String> = outer_needs
            .iter()
            .flat_map(|need| {
                expanded
                    .get(need)
                    .cloned()
                    .unwrap_or_else(|| vec![need.clone()])
            })
            .collect();
        let mut ids = Vec::new();
        for inner in &workflow.steps {
            let id = format!("{prefix}.{}", inner.id());
            let mut table = match inner {
                StepEntry::Text(text) => StepTable {
                    id: id.clone(),
                    targets: Some(vec![text.clone()]),
                    ..StepTable::default()
                },
                StepEntry::Table(table) => StepTable {
                    id: id.clone(),
                    targets: Some(inner.targets().iter().map(|t| (*t).to_owned()).collect()),
                    ..table.clone()
                },
            };
            let inner_needs: Vec<String> = inner
                .needs()
                .iter()
                .map(|need| format!("{prefix}.{need}"))
                .collect();
            table.needs = if inner_needs.is_empty() {
                outer.clone()
            } else {
                inner_needs
            };
            table.when = match (&outer_when, &table.when) {
                (Some(a), Some(b)) => Some(format!("({a}) && ({b})")),
                (Some(a), None) => Some(a.clone()),
                (None, b) => b.clone(),
            };
            modes.insert(id.clone(), mode);
            ids.push(id);
            out.push(StepEntry::Table(table));
        }
        expanded.insert(prefix, ids);
    }
    (out, modes)
}

#[expect(clippy::too_many_arguments)]
fn run_stretch(
    event: HookEvent,
    position: usize,
    entries: &[StepEntry],
    mut contract: codebase_contract::Contract,
    text: &str,
    fragments: Arc<Vec<crate::extends::Fragment>>,
    strict_index: bool,
    options: &RunOptions,
) -> ExitCode {
    let root = match std::env::current_dir() {
        Ok(root) => root,
        Err(error) => {
            say(&format!(
                "error: cannot find the current directory: {error}"
            ));
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    };
    let staged = match codebase_vcs::staged_existing(&root) {
        Ok(staged) => staged,
        Err(error) => {
            say(&format!("error: {}", error.message));
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    };
    let (steps, modes) = graph_steps(&contract, entries);
    let workflow = format!("{}-{position}", event.name());
    contract
        .workflows
        .insert(workflow.clone(), codebase_contract::Workflow { steps });
    let hook = Arc::new(Hook {
        event,
        contract,
        text: text.to_owned(),
        fragments,
        workflow: workflow.clone(),
        staged,
        modes,
        strict_index,
        root,
        scratch: Mutex::new(None),
        state: Mutex::new(RunState::default()),
    });
    crate::plan::set_hook(Some(Arc::clone(&hook)));
    let code = crate::run::run(&crate::run::Options {
        targets: vec![workflow],
        jobs: None,
        on_failure: codebase_run::OnFailure::Stop,
        kill_grace: 10_000,
        platform: None,
        base: None,
        observe: false,
        cache: options.cache,
        no_remote: false,
        summarize: false,
        cache_home: None,
        observe_report: None,
        json: options.json.clone(),
        annotate: false,
        plain: false,
        report_md: None,
        checks: false,
    });
    crate::plan::set_hook(None);
    let fixed = hook.restage(code == ExitCode::SUCCESS);
    // The scratch directory is removed with the last reference to the hook.
    drop(hook);
    if code == ExitCode::SUCCESS {
        fixed
    } else {
        code
    }
}

// ------------------------------------------------------------------ staged scope

/// What a hook run shares with the plan it makes: the loaded contract, the staged files, the
/// mode of each step and the scratch area of its snapshots (MIS-0094).
pub(crate) struct Hook {
    event: HookEvent,
    /// The merged contract, with the workflow of the hook's steps.
    pub(crate) contract: codebase_contract::Contract,
    pub(crate) text: String,
    pub(crate) fragments: Arc<Vec<crate::extends::Fragment>>,
    /// The name of the workflow made of the steps.
    workflow: String,
    pub(crate) staged: Vec<String>,
    modes: BTreeMap<String, StepMode>,
    strict_index: bool,
    root: PathBuf,
    scratch: Mutex<Option<Scratch>>,
    state: Mutex<RunState>,
}

#[derive(Default)]
struct RunState {
    /// The jobs `fix = "restage"` leaves for after the run.
    fixes: Vec<FixJob>,
    /// The tasks without a `staged` variant, said once.
    said: BTreeSet<String>,
}

/// A step with `fix = "restage"` that ran on a snapshot.
struct FixJob {
    step: String,
    /// The directory of the project, relative to the root.
    project: String,
    /// The paths relative to the root, as they were staged.
    files: Vec<String>,
    /// The command of the variant, with `{files}`.
    run: String,
    snapshot: PathBuf,
    before: PathBuf,
}

/// The scratch directory of one hook run, under the git directory: removed when the run ends,
/// and the ones that a killed run left are removed by the next.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn create(root: &Path) -> Result<Self, String> {
        let base = codebase_vcs::git_path(root, "codebase-hook").map_err(|e| e.message)?;
        fs::create_dir_all(&base)
            .map_err(|error| format!("cannot create `{}`: {error}", base.display()))?;
        sweep(&base);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = base.join(format!("{}-{stamp}", std::process::id()));
        fs::create_dir_all(&dir)
            .map_err(|error| format!("cannot create `{}`: {error}", dir.display()))?;
        Ok(Self { dir })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).ok();
    }
}

/// Removes the scratch directories of runs that are no longer there.
fn sweep(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name
            .split('-')
            .next()
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id() && !process_exists(pid) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
}

#[cfg(unix)]
fn process_exists(pid: u32) -> bool {
    let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    else {
        return true;
    };
    match rustix::process::test_kill_process(pid) {
        Ok(()) => true,
        Err(error) => error != rustix::io::Errno::SRCH,
    }
}

#[cfg(not(unix))]
fn process_exists(_pid: u32) -> bool {
    true
}

/// The most bytes of file arguments one command of a `staged` variant gets (DEC-0067): fixed,
/// so that the same files make the same commands on every system.
pub(crate) const ARGUMENT_BYTES: usize = 32 * 1024;

/// `files` in chunks whose paths, with a separator each, total at most `limit` bytes: a path
/// longer than that is a chunk of its own.
pub(crate) fn chunks(files: &[String], limit: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut size = 0;
    for file in files {
        let cost = file.len() + 1;
        match out.last_mut() {
            Some(last) if size + cost <= limit => {
                last.push(file.clone());
                size += cost;
            }
            Some(_) | None => {
                out.push(vec![file.clone()]);
                size = cost;
            }
        }
    }
    out
}

fn under<'p>(project: &str, path: &'p str) -> Option<&'p str> {
    if project == "." || project.is_empty() {
        Some(path)
    } else {
        path.strip_prefix(project)
            .and_then(|rest| rest.strip_prefix('/'))
    }
}

/// `'text'` for a command line of `run`; `None` when the text holds a quote.
fn quoted(text: &str) -> Option<String> {
    (!text.contains(['\'', '\n', '\r'])).then(|| format!("'{text}'"))
}

impl Hook {
    fn scratch_dir(&self) -> Result<PathBuf, String> {
        let mut slot = self
            .scratch
            .lock()
            .map_err(|_| "the scratch area is not usable".to_owned())?;
        if slot.is_none() {
            *slot = Some(Scratch::create(&self.root)?);
        }
        slot.as_ref()
            .map(|scratch| scratch.dir.clone())
            .ok_or_else(|| "the scratch area is not usable".to_owned())
    }

    fn environment(message: String) -> ExitCode {
        say(&format!("error: {message}"));
        ExitCode::from(EXIT_ENVIRONMENT)
    }

    /// The workflow, the staged files, and the loaded contract, for the plan.
    pub(crate) fn event_name(&self) -> &'static str {
        self.event.name()
    }

    /// Shapes the plan of the hook: each task of a step runs where the step's scope says, or
    /// not at all when it has nothing to run on (MIS-0094). A task that runs on the staged
    /// files becomes the command `codebase hook exec SPEC`, which runs the variant of the task
    /// in a snapshot of the index, with `{files}` in chunks.
    pub(crate) fn apply(&self, plan: &mut codebase_plan::Plan) -> Result<(), ExitCode> {
        let unstaged: BTreeSet<String> = codebase_vcs::unstaged_paths(&self.root)
            .map_err(|error| Self::environment(error.message))?
            .into_iter()
            .collect();
        let mut dropped: BTreeSet<String> = BTreeSet::new();
        let mut notes: Vec<String> = Vec::new();
        let steps: Vec<codebase_plan::PlanStep> = plan
            .steps
            .iter()
            .filter(|step| step.workflow == self.workflow)
            .cloned()
            .collect();
        for step in &steps {
            let base = step.id.split('[').next().unwrap_or(&step.id);
            let mode = self.modes.get(base).copied().unwrap_or(StepMode {
                scope: Scope::Project,
                restage: false,
            });
            let mut seen_unstaged: BTreeSet<&String> = BTreeSet::new();
            let mut whole = false;
            for id in &step.tasks {
                let Some(task) = plan.tasks.iter_mut().find(|task| &task.id == id) else {
                    continue;
                };
                let project = task.cwd.clone();
                let mine: Vec<&String> = self
                    .staged
                    .iter()
                    .filter(|path| under(&project, path).is_some())
                    .collect();
                let variant = task.staged.clone();
                let on_files = match (mode.scope, &variant) {
                    (Scope::Staged, Some(variant)) => {
                        let matching: Vec<String> = mine
                            .iter()
                            .filter(|path| {
                                under(&project, path).is_some_and(|rel| {
                                    codebase_model::glob_matches(&variant.glob, rel)
                                })
                            })
                            .map(|path| (*path).clone())
                            .collect();
                        if matching.is_empty() {
                            dropped.insert(id.clone());
                            continue;
                        }
                        Some((variant.clone(), matching))
                    }
                    (Scope::Staged, None) => {
                        if let Ok(mut state) = self.state.lock()
                            && state.said.insert(task.name.clone())
                        {
                            notes.push(format!(
                                "`{}` has no `staged` variant: it runs on the whole project for each project with a staged file",
                                task.name
                            ));
                        }
                        None
                    }
                    (Scope::Project | Scope::All, _) => None,
                };
                if on_files.is_none() && mode.scope != Scope::All && mine.is_empty() {
                    dropped.insert(id.clone());
                    continue;
                }
                match on_files {
                    Some((variant, matching)) => {
                        self.file_wise(task, &variant, &matching, step, mode)?;
                    }
                    None => {
                        whole = true;
                        if self.strict_index {
                            self.whole_snapshot(task)?;
                        } else {
                            for path in &unstaged {
                                if under(&project, path).is_some() {
                                    seen_unstaged.insert(path);
                                }
                            }
                        }
                    }
                }
            }
            if whole && !seen_unstaged.is_empty() {
                notes.push(format!(
                    "{} saw {} unstaged change(s); the commit may differ",
                    step.id,
                    seen_unstaged.len()
                ));
            }
        }
        if !dropped.is_empty() {
            plan.tasks.retain(|task| !dropped.contains(&task.id));
            for task in &mut plan.tasks {
                task.needs.retain(|need| !dropped.contains(need));
            }
            plan.edges
                .retain(|edge| !dropped.contains(&edge.from) && !dropped.contains(&edge.to));
            for step in &mut plan.steps {
                step.tasks.retain(|id| !dropped.contains(id));
            }
        }
        for note in notes {
            crate::print::stdout(&format!("{note}\n"));
        }
        Ok(())
    }

    /// The task runs the variant on a snapshot of the staged files that match.
    fn file_wise(
        &self,
        task: &mut codebase_plan::Task,
        variant: &codebase_contract::StagedVariant,
        files: &[String],
        step: &codebase_plan::PlanStep,
        mode: StepMode,
    ) -> Result<(), ExitCode> {
        let scratch = self.scratch_dir().map_err(Self::environment)?;
        let snapshot = scratch.join("snapshot");
        fs::create_dir_all(&snapshot).map_err(|e| Self::environment(e.to_string()))?;
        codebase_vcs::checkout_index(&self.root, files, &snapshot)
            .map_err(|error| Self::environment(error.message))?;
        let before = scratch.join("before");
        if mode.restage {
            fs::create_dir_all(&before).map_err(|e| Self::environment(e.to_string()))?;
            codebase_vcs::checkout_index(&self.root, files, &before)
                .map_err(|error| Self::environment(error.message))?;
        }
        let relative: Vec<String> = files
            .iter()
            .filter_map(|path| under(&task.cwd, path).map(str::to_owned))
            .collect();
        // The key of the cache is the command, and the command names the spec by a digest of
        // what the task runs on: the variant, the project and the staged content of the files
        // (S1). The list of paths is in it only through those digests.
        let digest = {
            let mut hash = codebase_cache::key::Hasher::new();
            hash.update(variant.run.as_bytes());
            hash.update(&[0]);
            hash.update(task.cwd.as_bytes());
            for path in &relative {
                let content = fs::read(snapshot.join(&task.cwd).join(path))
                    .map_err(|e| Self::environment(e.to_string()))?;
                hash.update(&[0]);
                hash.update(path.as_bytes());
                hash.update(&[0]);
                hash.update(&codebase_cache::key::Sum::of(&content).0);
            }
            hash.finish().hex()
        };
        let spec = scratch.join(format!("spec-{digest}.json"));
        let document = serde_json::json!({
            "run": variant.run,
            "snapshot": snapshot.display().to_string(),
            "project": task.cwd,
            "files": relative,
        });
        fs::write(&spec, document.to_string()).map_err(|e| Self::environment(e.to_string()))?;
        let exe = std::env::current_exe().map_err(|e| Self::environment(e.to_string()))?;
        let command = quoted(&exe.to_string_lossy()).ok_or_else(|| {
            Self::environment("the path of `codebase` has a quote or a new line in it".to_owned())
        })?;
        task.command = codebase_plan::Command::Run(format!("{command} hook exec {digest}"));
        // What the task runs on is the snapshot, in the digest. The key also reads the listed
        // files in the working tree (the cache reads nothing else): a file with an unstaged
        // change is a different key, which is a miss and never a wrong hit. A path the matcher
        // would read as a pattern leaves the task uncached.
        // A step that fixes files is never cached: a hit would skip the fix.
        if mode.restage
            || relative.iter().any(|path| {
                path.contains(['*', '?', '[', ']', '{', '}', '\\']) || path.starts_with('!')
            })
        {
            task.cache = Some(false);
            task.inputs.clear();
        } else {
            task.inputs.clone_from(&relative);
        }
        if mode.restage
            && let Ok(mut state) = self.state.lock()
        {
            state.fixes.push(FixJob {
                step: step.id.clone(),
                project: task.cwd.clone(),
                files: files.to_vec(),
                run: variant.run.clone(),
                snapshot: snapshot.clone(),
                before,
            });
        }
        Ok(())
    }

    /// `strict_index`: the task runs on a snapshot of the whole index.
    fn whole_snapshot(&self, task: &mut codebase_plan::Task) -> Result<(), ExitCode> {
        let scratch = self.scratch_dir().map_err(Self::environment)?;
        let whole = scratch.join("index");
        if !whole.exists() {
            fs::create_dir_all(&whole).map_err(|e| Self::environment(e.to_string()))?;
            codebase_vcs::checkout_all(&self.root, &whole)
                .map_err(|error| Self::environment(error.message))?;
        }
        let at = if task.cwd == "." {
            whole
        } else {
            whole.join(&task.cwd)
        };
        task.cwd = at.display().to_string();
        task.cache = Some(false);
        Ok(())
    }

    /// After a run that succeeded: the files a `fix = "restage"` step changed are written to
    /// the working tree and added, when none of them has an unstaged change; otherwise nothing
    /// is written and the hook fails with the diff.
    fn restage(&self, succeeded: bool) -> ExitCode {
        let jobs = match self.state.lock() {
            Ok(mut state) => std::mem::take(&mut state.fixes),
            Err(_) => return ExitCode::SUCCESS,
        };
        if !succeeded || jobs.is_empty() {
            return ExitCode::SUCCESS;
        }
        let unstaged: BTreeSet<String> = match codebase_vcs::unstaged_paths(&self.root) {
            Ok(paths) => paths.into_iter().collect(),
            Err(error) => return Self::environment(error.message),
        };
        let mut changes: Vec<(&FixJob, String, Vec<u8>)> = Vec::new();
        let mut problems: Vec<String> = Vec::new();
        for job in &jobs {
            for file in &job.files {
                let after = match fs::read(job.snapshot.join(file)) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        problems.push(format!(
                            "error: the fix of `{}` deleted or renamed `{file}`\n   = why: a fix that removes a file is not one a hook applies\n   = fix: make the fixer rewrite the file in place",
                            job.step
                        ));
                        continue;
                    }
                };
                if fs::read(job.before.join(file)).is_ok_and(|old| old == after) {
                    continue;
                }
                changes.push((job, file.clone(), after));
            }
        }
        if !problems.is_empty() {
            for problem in &problems {
                say(problem);
            }
            return ExitCode::from(1);
        }
        let conflicts: Vec<&(&FixJob, String, Vec<u8>)> = changes
            .iter()
            .filter(|(_, file, _)| unstaged.contains(file))
            .collect();
        if !conflicts.is_empty() {
            for (job, file, _) in &conflicts {
                say(&format!(
                    "error: the fix of `{}` changes `{file}`, which has unstaged changes: the fix is not written",
                    job.step
                ));
                let diff = codebase_vcs::diff_files(
                    &job.before.join(file),
                    &job.snapshot.join(file),
                    file,
                );
                for line in diff.lines() {
                    say(line);
                }
                let shown: Vec<String> = job
                    .files
                    .iter()
                    .filter_map(|path| under(&job.project, path))
                    .map(quote_for_shell)
                    .collect();
                let command = job.run.replace("{files}", &shown.join(" "));
                let go = if job.project == "." {
                    String::new()
                } else {
                    format!("cd {} && ", quote_for_shell(&job.project))
                };
                say(&format!(
                    "   = fix: stage or stash the changes of `{file}` and commit again, or apply the fix yourself: `{go}{command}`"
                ));
            }
            return ExitCode::from(1);
        }
        let mut added = Vec::new();
        for (_, file, bytes) in &changes {
            let path = self.root.join(file);
            if let Err(message) = self.write_through_no_link(&path, file, bytes) {
                say(&format!("error: {message}"));
                return ExitCode::from(1);
            }
            added.push(file.clone());
        }
        if let Err(error) = codebase_vcs::add_paths(&self.root, &added) {
            return Self::environment(error.message);
        }
        for file in &added {
            println!("restaged {file}");
        }
        ExitCode::SUCCESS
    }

    /// Writes `bytes` over a file that is not a link and has no link above it, keeping its mode.
    fn write_through_no_link(&self, path: &Path, shown: &str, bytes: &[u8]) -> Result<(), String> {
        for ancestor in Path::new(shown).ancestors() {
            let at = self.root.join(ancestor);
            if fs::symlink_metadata(&at).is_ok_and(|meta| meta.file_type().is_symlink()) {
                return Err(format!(
                    "`{}` is or is under a link: the fix is not written through it",
                    ancestor.display()
                ));
            }
        }
        let mode = fs::metadata(path).ok().map(|meta| meta.permissions());
        codebase_template::write_atomic(path, bytes)
            .map_err(|error| format!("cannot write `{shown}`: {error}"))?;
        if let Some(mode) = mode {
            fs::set_permissions(path, mode).ok();
        }
        Ok(())
    }
}

fn quote_for_shell(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ','))
        && !text.starts_with('-')
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// `codebase hook exec DIGEST`: what a task that runs on the staged files is. It runs the
/// variant of the task in the snapshot, in the directory of the project, once for each chunk
/// of the files (the argument `{files}` is replaced by one argument per path, never split by a
/// shell). Standard output and error are the command's own; the exit code is the first that
/// is not 0.
pub(crate) fn exec(digest: &str) -> ExitCode {
    let found = (|| -> Option<PathBuf> {
        if digest.is_empty() || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let base = codebase_vcs::git_path(Path::new("."), "codebase-hook").ok()?;
        fs::read_dir(base).ok()?.flatten().find_map(|run| {
            let spec = run.path().join(format!("spec-{digest}.json"));
            spec.is_file().then_some(spec)
        })
    })();
    let Some(spec) = found else {
        say(&format!(
            "error: `codebase hook exec {digest}` is run by a hook, which writes its spec first"
        ));
        return ExitCode::from(EXIT_USAGE);
    };
    let text = match fs::read_to_string(&spec) {
        Ok(text) => text,
        Err(error) => {
            say(&format!("error: cannot read `{}`: {error}", spec.display()));
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    };
    let Ok(document) = serde_json::from_str::<Value>(&text) else {
        say("error: the spec of a staged task is not JSON");
        return ExitCode::from(EXIT_USAGE);
    };
    let field = |name: &str| document.get(name).and_then(Value::as_str).unwrap_or("");
    let files: Vec<String> = document
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter_map(|file| file.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut directory = PathBuf::from(field("snapshot"));
    let project = field("project");
    if project != "." && !project.is_empty() {
        directory.push(project);
    }
    let segments = match codebase_run::parse_run(field("run")) {
        Ok(segments) => segments,
        Err(error) => {
            say(&format!(
                "error: the `staged.run` of the task: {}",
                error.what
            ));
            return ExitCode::from(EXIT_USAGE);
        }
    };
    for segment in &segments {
        if segment
            .argv
            .iter()
            .any(|word| word != "{files}" && word.contains("{files}"))
        {
            say(
                "error: `{files}` of `staged.run` must be a word of its own: it becomes one argument per path",
            );
            return ExitCode::from(EXIT_USAGE);
        }
        let uses_files = segment.argv.iter().any(|word| word == "{files}");
        let fixed: usize = segment.argv.iter().map(|word| word.len() + 1).sum();
        let groups = if uses_files {
            chunks(&files, ARGUMENT_BYTES.saturating_sub(fixed).max(1))
        } else {
            vec![Vec::new()]
        };
        for group in groups {
            let mut argv: Vec<&str> = Vec::new();
            for word in &segment.argv {
                if word == "{files}" {
                    argv.extend(group.iter().map(String::as_str));
                } else {
                    argv.push(word);
                }
            }
            let Some((program, args)) = argv.split_first() else {
                continue;
            };
            let mut command = std::process::Command::new(program);
            command
                .args(args)
                .current_dir(&directory)
                .stdin(std::process::Stdio::null());
            for (name, value) in &segment.env {
                command.env(name, value);
            }
            match command.status() {
                Ok(status) if status.success() => {}
                Ok(status) => {
                    return ExitCode::from(
                        u8::try_from(status.code().unwrap_or(1)).unwrap_or(1).max(1),
                    );
                }
                Err(error) => {
                    say(&format!("error: cannot run `{program}`: {error}"));
                    return ExitCode::from(EXIT_ENVIRONMENT);
                }
            }
        }
    }
    ExitCode::SUCCESS
}

// ------------------------------------------------------------------ the dispatcher

/// The format of the dispatcher: the `v<N>` of its marker line.
const DISPATCHER_VERSION: u32 = 1;
const MARKER: &str = "# codebase-hook v";
const PREVIOUS: &str = "codebase-previous";
const BACKUP: &str = "codebase-backup";
/// Exit status of an install that was refused.
const EXIT_REFUSED: u8 = 1;

/// The text of the dispatcher of `event`: a short POSIX `sh` script (design/17 section 5). It
/// looks for `codebase` on `PATH`, then in `$CODEBASE_HOME/bin`, and runs `codebase hook run`;
/// when it finds none it says so on one line and passes or fails as `on_missing` says. A hook
/// that install moved aside runs after Codebase's steps, with the same arguments. It reads no
/// standard input.
fn dispatcher(event: HookEvent, on_missing: OnMissing) -> String {
    let when_missing = match on_missing {
        OnMissing::Warn => "",
        OnMissing::Fail => "  status=1\n",
    };
    format!(
        "#!/bin/sh\n{MARKER}{DISPATCHER_VERSION}\n# codebase {version}\n# on_missing = {word}\n\
         # Written by `codebase hooks install`; `codebase hooks uninstall` removes it.\n\
         hook={name}\nstatus=0\n\
         if command -v codebase >/dev/null 2>&1; then\n\
         \x20 codebase hook run \"$hook\" \"$@\" || status=$?\n\
         elif [ -n \"${{CODEBASE_HOME:-}}\" ] && [ -f \"$CODEBASE_HOME/bin/codebase\" ]; then\n\
         \x20 \"$CODEBASE_HOME/bin/codebase\" hook run \"$hook\" \"$@\" || status=$?\n\
         else\n\
         \x20 echo \"codebase: not found on PATH or in CODEBASE_HOME, the $hook hook did not run\" >&2\n\
         {when_missing}fi\n\
         case $0 in */*) dir=${{0%/*}} ;; *) dir=. ;; esac\n\
         previous=\"$dir/$hook.{PREVIOUS}\"\n\
         if [ -x \"$previous\" ]; then\n\
         \x20 \"$previous\" \"$@\" || {{ code=$?; [ \"$status\" -ne 0 ] || status=$code; }}\n\
         fi\n\
         exit \"$status\"\n",
        version = env!("CARGO_PKG_VERSION"),
        word = on_missing.word(),
        name = event.name(),
    )
}

/// Who owns a hook file.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Owner {
    /// Codebase's dispatcher: the format version and the version of Codebase that wrote it.
    Codebase { format: u32, written_by: String },
    /// A tool that is recognised by what its scripts say.
    Tool(&'static str),
    /// A hook that is no one Codebase knows.
    Other,
}

impl Owner {
    /// The short name of `status --json`.
    fn short(&self) -> &str {
        match self {
            Self::Codebase { .. } => "codebase",
            Self::Tool(name) => name,
            Self::Other => "other",
        }
    }

    /// How an error names it.
    fn shown(&self) -> &str {
        match self {
            Self::Codebase { .. } => "codebase",
            Self::Tool("pre-commit") => "pre-commit (https://pre-commit.com)",
            Self::Tool(name) => name,
            Self::Other => "no tool Codebase knows",
        }
    }
}

/// The owner of a hook file with this text. `in_husky_dir` is `core.hooksPath` ending in
/// `.husky/_`, the directory husky generates.
fn owner_of(text: &str, in_husky_dir: bool) -> Owner {
    let marked = text.lines().take(4).find_map(|line| {
        line.strip_prefix(MARKER)
            .and_then(|number| number.trim().parse::<u32>().ok())
    });
    if let Some(format) = marked {
        let written_by = text
            .lines()
            .take(4)
            .find_map(|line| line.strip_prefix("# codebase "))
            .map(|rest| rest.trim().to_owned())
            .unwrap_or_default();
        return Owner::Codebase { format, written_by };
    }
    if in_husky_dir || text.contains("husky") {
        Owner::Tool("husky")
    } else if text.contains("File generated by pre-commit") {
        Owner::Tool("pre-commit")
    } else if text.contains("LEFTHOOK") {
        Owner::Tool("lefthook")
    } else {
        Owner::Other
    }
}

/// `core.hooksPath` ending in `.husky/_`.
fn is_husky_dir(hooks_path: Option<&str>) -> bool {
    hooks_path.is_some_and(|path| {
        let path = path.trim_end_matches(['/', '\\']);
        path == ".husky/_" || path.ends_with("/.husky/_")
    })
}

/// What a hook file is, for one event.
enum State {
    Absent,
    Ours { stale: bool, written_by: String },
    Foreign(Owner),
}

struct Entry {
    event: HookEvent,
    path: PathBuf,
    state: State,
    /// `<name>.codebase-previous` is there.
    chained: bool,
    backup: bool,
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read `{}`: {error}", path.display())),
    }
}

fn entry_of(
    location: &HooksLocation,
    event: HookEvent,
    on_missing: OnMissing,
) -> Result<Entry, String> {
    let path = location.dir.join(event.name());
    let husky = is_husky_dir(location.hooks_path.as_deref());
    let state = match read_text(&path)? {
        None => State::Absent,
        Some(text) => match owner_of(&text, husky) {
            Owner::Codebase { written_by, .. } => State::Ours {
                stale: text != dispatcher(event, on_missing),
                written_by,
            },
            other @ (Owner::Tool(_) | Owner::Other) => State::Foreign(other),
        },
    };
    let beside = |suffix: &str| location.dir.join(format!("{}.{suffix}", event.name()));
    Ok(Entry {
        event,
        state,
        chained: beside(PREVIOUS).exists(),
        backup: beside(BACKUP).exists(),
        path,
    })
}

/// The hooks directory and the entries of both events, or the exit code after the problem was
/// printed.
fn survey(on_missing: OnMissing) -> Result<(HooksLocation, Vec<Entry>), ExitCode> {
    let cwd = std::env::current_dir().map_err(|error| {
        say(&format!(
            "error: cannot find the current directory: {error}"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let location = hooks_location(&cwd).map_err(|error| {
        say(&format!("error: {}", error.message));
        if error.kind == GitErrorKind::NotARepository {
            say("   = fix: run the command inside the repository");
        }
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let mut entries = Vec::new();
    for event in HookEvent::ALL {
        match entry_of(&location, event, on_missing) {
            Ok(entry) => entries.push(entry),
            Err(message) => {
                say(&format!("error: {message}"));
                return Err(ExitCode::from(EXIT_ENVIRONMENT));
            }
        }
    }
    Ok((location, entries))
}

/// The `on_missing` policy and the steps of each event, as the install prints them.
type Policy = (OnMissing, Vec<(HookEvent, Vec<String>)>);

fn policy() -> Result<Policy, ExitCode> {
    let now = check::clock(None)?;
    let (contract, _) = check::load_contract(now)?;
    let steps = HookEvent::ALL
        .iter()
        .map(|event| {
            let names = hook_entries(contract.hooks.as_ref(), *event)
                .iter()
                .map(|entry| match entry {
                    HookEntry::Builtin(step) => step_name(*step).to_owned(),
                    HookEntry::Step(step) => step.id().to_owned(),
                })
                .collect();
            (*event, names)
        })
        .collect();
    Ok((hook_on_missing(contract.hooks.as_ref()), steps))
}

fn step_name(step: HookStep) -> &'static str {
    match step {
        HookStep::Check => "codebase:check",
        HookStep::CommitMsg => "codebase:commit-msg",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    path.with_file_name(format!("{}.{suffix}", file_name(path)))
}

/// What `install` was asked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Refuse,
    Chain,
}

pub(crate) struct InstallOptions {
    pub(crate) mode: Mode,
    pub(crate) force: bool,
}

fn refuse(lines: &[String]) -> ExitCode {
    for line in lines {
        say(line);
    }
    ExitCode::from(EXIT_REFUSED)
}

/// Whether git would run the file (a file that is not executable is skipped by git, with a
/// hint). Always true where there is no execute bit.
fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Writes `text` as an executable file, whole or not at all.
fn write_executable(path: &Path, text: &str) -> Result<(), String> {
    let temporary = beside(path, "codebase-tmp");
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755))?;
        }
        fs::rename(&temporary, path)
    };
    write().map_err(|error| {
        fs::remove_file(&temporary).ok();
        format!("cannot write `{}`: {error}", path.display())
    })
}

/// `codebase hooks install [--mode refuse|chain] [--force]`.
pub(crate) fn install(options: &InstallOptions) -> ExitCode {
    let (on_missing, steps) = match policy() {
        Ok(found) => found,
        Err(code) => return code,
    };
    let (location, entries) = match survey(on_missing) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let husky = is_husky_dir(location.hooks_path.as_deref());
    // Everything that stops the install is found before anything is written.
    if husky && !options.force {
        return refuse(&[
            format!(
                "error: `core.hooksPath` is `{}`, the directory husky generates: another tool set it",
                location.hooks_path.as_deref().unwrap_or("")
            ),
            "   = why: husky rewrites that directory, and Codebase never edits `core.hooksPath`".to_owned(),
            "   = fix: let husky call `codebase hook run <event>` from its own scripts, or run `codebase hooks install --force` to write the dispatchers there (a hook husky wrote is kept as `<name>.codebase-backup`)".to_owned(),
        ]);
    }
    let mut lines = Vec::new();
    for entry in &entries {
        if let State::Foreign(owner) = &entry.state {
            let wanted = if options.force {
                BACKUP
            } else if options.mode == Mode::Chain {
                PREVIOUS
            } else {
                lines.push(format!(
                    "error: `{}` is a hook that is not Codebase's ({})",
                    entry.path.display(),
                    owner.shown()
                ));
                lines.push("   = why: install does not replace a hook it does not own".to_owned());
                lines.push(format!(
                    "   = fix: `codebase hooks install --mode chain` keeps it as `{}` and runs it after Codebase's steps",
                    beside(&entry.path, PREVIOUS).display()
                ));
                lines.push(format!(
                    "          `codebase hooks install --force` replaces it and keeps `{}`",
                    beside(&entry.path, BACKUP).display()
                ));
                lines.push(
                    "          or remove or move the file yourself and run `codebase hooks install` again".to_owned(),
                );
                continue;
            };
            if wanted == PREVIOUS && !is_executable(&entry.path) {
                lines.push(format!(
                    "error: `{}` is not executable: git does not run it, so chaining it would change what a commit does",
                    entry.path.display()
                ));
                lines.push(format!(
                    "   = fix: `chmod +x {}` and run the install again, or `codebase hooks install --force` to replace it and keep `{}`",
                    entry.path.display(),
                    beside(&entry.path, BACKUP).display()
                ));
                continue;
            }
            let target = beside(&entry.path, wanted);
            if target.exists() {
                lines.push(format!(
                    "error: `{}` is not Codebase's and `{}` is already there",
                    entry.path.display(),
                    target.display()
                ));
                lines.push(
                    "   = fix: move or remove the older copy, then run the install again"
                        .to_owned(),
                );
            }
        }
    }
    if !lines.is_empty() {
        return refuse(&lines);
    }
    if let Err(error) = fs::create_dir_all(&location.dir) {
        say(&format!(
            "error: cannot create `{}`: {error}",
            location.dir.display()
        ));
        return ExitCode::from(EXIT_ENVIRONMENT);
    }
    println!("hooks directory: {}", location.dir.display());
    for entry in &entries {
        let shown_steps = steps
            .iter()
            .find(|(event, _)| *event == entry.event)
            .map(|(_, steps)| steps.join(", "))
            .unwrap_or_default();
        let name = entry.event.name();
        match &entry.state {
            State::Ours { stale: false, .. } => {
                println!("{name}: already installed (runs {shown_steps})");
                continue;
            }
            State::Ours { stale: true, .. } => println!("{name}: refreshed (runs {shown_steps})"),
            State::Absent => println!("{name}: installed (runs {shown_steps})"),
            State::Foreign(_) => {
                let kept = if options.force { BACKUP } else { PREVIOUS };
                let target = beside(&entry.path, kept);
                if let Err(error) = fs::rename(&entry.path, &target) {
                    say(&format!(
                        "error: cannot move `{}` to `{}`: {error}",
                        entry.path.display(),
                        target.display()
                    ));
                    return ExitCode::from(EXIT_ENVIRONMENT);
                }
                println!(
                    "{name}: installed (runs {shown_steps}); the hook that was there is kept as `{}`",
                    target.display()
                );
            }
        }
        if let Err(message) = write_executable(&entry.path, &dispatcher(entry.event, on_missing)) {
            say(&format!("error: {message}"));
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    }
    ExitCode::SUCCESS
}

/// `codebase hooks uninstall`: removes the dispatchers (the files that carry the marker) and
/// puts back what install moved aside. Needs no contract.
pub(crate) fn uninstall() -> ExitCode {
    let (location, entries) = match survey(OnMissing::Warn) {
        Ok(found) => found,
        Err(code) => return code,
    };
    println!("hooks directory: {}", location.dir.display());
    let mut any = false;
    for entry in &entries {
        let name = entry.event.name();
        match &entry.state {
            State::Absent => {}
            State::Foreign(owner) => {
                any = true;
                println!(
                    "{name}: left alone, it is not Codebase's ({})",
                    owner.shown()
                );
            }
            State::Ours { .. } => {
                any = true;
                if let Err(error) = fs::remove_file(&entry.path) {
                    say(&format!(
                        "error: cannot remove `{}`: {error}",
                        entry.path.display()
                    ));
                    return ExitCode::from(EXIT_ENVIRONMENT);
                }
                let mut restored = None;
                for suffix in [PREVIOUS, BACKUP] {
                    let kept = beside(&entry.path, suffix);
                    if kept.exists() && restored.is_none() {
                        if let Err(error) = fs::rename(&kept, &entry.path) {
                            say(&format!(
                                "error: cannot restore `{}`: {error}",
                                kept.display()
                            ));
                            return ExitCode::from(EXIT_ENVIRONMENT);
                        }
                        restored = Some(kept);
                    }
                }
                match restored {
                    Some(kept) => println!("{name}: removed, `{}` put back", kept.display()),
                    None => println!("{name}: removed"),
                }
            }
        }
    }
    if !any {
        println!("nothing to uninstall: no hook of Codebase's here");
    }
    ExitCode::SUCCESS
}

/// `codebase hooks status [--json]`: per event, who owns the hook file, its version, and
/// whether it is stale (written by another version of Codebase, or with another `on_missing`).
pub(crate) fn status(json: bool) -> ExitCode {
    let (on_missing, _) = match policy() {
        Ok(found) => found,
        Err(code) => return code,
    };
    let (location, entries) = match survey(on_missing) {
        Ok(found) => found,
        Err(code) => return code,
    };
    if json {
        let hooks: Vec<Value> = entries.iter().map(entry_json).collect();
        let document = json!({
            "schema": "codebase-hooks-status/1",
            "hooks_dir": location.dir.display().to_string(),
            "core_hooks_path": location.hooks_path,
            "on_missing": on_missing.word(),
            "hooks": hooks,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&document).unwrap_or_default()
        );
        return ExitCode::SUCCESS;
    }
    println!("hooks directory: {}", location.dir.display());
    for entry in &entries {
        let name = entry.event.name();
        let chained = if entry.chained {
            format!(", chains `{}`", beside(&entry.path, PREVIOUS).display())
        } else {
            String::new()
        };
        match &entry.state {
            State::Absent => println!("{name}: not installed{chained}"),
            State::Foreign(owner) => {
                println!("{name}: {} (not Codebase's)", owner.short());
            }
            State::Ours { stale, written_by } => {
                let from = if written_by.is_empty() {
                    String::new()
                } else {
                    format!(" (codebase {written_by})")
                };
                if *stale {
                    println!(
                        "{name}: codebase v{DISPATCHER_VERSION}{from}, stale: run `codebase hooks install` to refresh it{chained}"
                    );
                } else {
                    println!("{name}: codebase v{DISPATCHER_VERSION}{from}, current{chained}");
                }
            }
        }
    }
    ExitCode::SUCCESS
}

fn entry_json(entry: &Entry) -> Value {
    let (owner, version, written_by, stale) = match &entry.state {
        State::Absent => ("none", Value::Null, Value::Null, false),
        State::Foreign(owner) => (owner.short(), Value::Null, Value::Null, false),
        State::Ours { stale, written_by } => (
            "codebase",
            json!(DISPATCHER_VERSION),
            json!(written_by),
            *stale,
        ),
    };
    json!({
        "event": entry.event.name(),
        "file": entry.path.display().to_string(),
        "owner": owner,
        "version": version,
        "codebase": written_by,
        "stale": stale,
        "chained": entry.chained,
        "backup": entry.backup,
    })
}
