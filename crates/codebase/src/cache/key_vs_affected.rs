//! Milestone J5 of MIS-0054: the key agrees with `--affected`, on generated repositories.
//!
//! The repositories are those of MIS-0039 J3 (`crates/codebase-plan/tests/support/generate.rs`,
//! fixed seeds): a base and a head, as maps of a path to its bytes, to which this test adds the
//! mode of each file (one more byte at the end of the bytes the oracle and the tree see, not of
//! the file the model reads). For every task of the head plan that has a key at the base and at
//! the head:
//!
//! - equal keys: the independent oracle (the one of `affected_property.rs`, with its own glob
//!   matcher, here taking the `!` exclusions into account exactly, since a key does) finds its
//!   key-relevant definition, every file its inputs match, its manifests, its lockfiles, the
//!   files of the projects it depends on, the global files and the keys of its needs unchanged;
//! - different keys: the oracle finds something of that list changed (no false hit).
//!
//! The same property fails under each of three faults put in the gathering on purpose
//! (`gather::fault`): `dep_projects` dropped, the `!` exclusions ignored, the executable bit
//! dropped. It lives in the binary because the gathering does (`codebase-cache` is pure and does
//! not depend on the plan).

#[path = "../../../codebase-plan/tests/support/generate.rs"]
mod generate;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use codebase_cache::key::{Sum, key};
use codebase_model::Workspace;
use codebase_plan::{Task, plan, resolve};
use codebase_tools::Platform;
use generate::{Case, Files, Rng, Side, case, task_names};

use super::gather::{Setup, fault};
use super::tree::{Stat, Tree};
use crate::exec::{Environment, System};

/// The number of valid cases the property needs.
const CASES: usize = 2_000;
/// The seeds tried, at most.
const SEEDS: u64 = 10_000;

/// The lockfiles of each ecosystem, written here again for the oracle.
fn lockfiles(ecosystem: &str) -> &'static [&'static str] {
    match ecosystem {
        "npm" => &[
            "package-lock.json",
            "npm-shrinkwrap.json",
            "yarn.lock",
            "pnpm-lock.yaml",
            "bun.lock",
            "bun.lockb",
        ],
        "cargo" => &["Cargo.lock"],
        _ => &[],
    }
}

// ----------------------------------------------------------------- the oracle's own glob

/// Whether the segment `pattern` (`*` any characters, `?` one) matches `text`.
fn segment(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => {
            segment(rest, text)
                || text
                    .split_first()
                    .is_some_and(|(_, tail)| segment(pattern, tail))
        }
        Some((p, rest)) => text
            .split_first()
            .is_some_and(|(t, tail)| (*p == '?' || p == t) && segment(rest, tail)),
    }
}

fn segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => {
            segments(rest, path)
                || path
                    .split_first()
                    .is_some_and(|(_, tail)| segments(pattern, tail))
        }
        Some((first, rest)) => path.split_first().is_some_and(|(head, tail)| {
            let p: Vec<char> = first.chars().collect();
            let t: Vec<char> = head.chars().collect();
            segment(&p, &t) && segments(rest, tail)
        }),
    }
}

/// Whether the glob `pattern`, relative to the root, matches `path` or a path under it.
fn could_match(pattern: &str, path: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let t: Vec<&str> = path.split('/').collect();
    segments(&p, &t) || {
        let mut under = p.clone();
        under.push("**");
        segments(&under, &t)
    }
}

/// `entry` of a task of `project` as a glob relative to the root; `None` when it can be any
/// file (an entry the oracle cannot read: `^`, `@`, braces, brackets, or out of the
/// repository).
fn rooted(project: &str, entry: &str) -> Option<String> {
    if entry.is_empty()
        || entry.starts_with('^')
        || entry.starts_with('@')
        || entry.contains(['{', '}', '[', ']', '\\'])
    {
        return None;
    }
    let (base, rest) = match entry.strip_prefix('/') {
        Some(rest) => ("", rest),
        None => (project, entry),
    };
    let mut parts: Vec<&str> = base
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// Whether an exclusion entry (`!x`) of `entries` takes `path` out.
fn excluded_by(project: &str, entries: &[String], path: &str) -> bool {
    entries
        .iter()
        .filter_map(|e| e.strip_prefix('!'))
        .any(|entry| rooted(project, entry).is_some_and(|glob| could_match(&glob, path)))
}

/// The paths of `files` the inputs of `task` select, by the oracle's own matcher; `None` for an
/// entry it cannot read.
fn selected(files: &Files, task: &Task) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for entry in task.inputs.iter().filter(|e| !e.starts_with('!')) {
        let glob = rooted(&task.project, entry)?;
        out.extend(
            files
                .keys()
                .filter(|p| could_match(&glob, p) && !excluded_by(&task.project, &task.inputs, p))
                .cloned(),
        );
    }
    Some(out)
}

// ----------------------------------------------------------------- the oracle

/// The facts of one state the oracle reads.
struct State<'a> {
    files: &'a Files,
    workspace: &'a Workspace,
    tasks: Option<BTreeMap<String, Task>>,
}

/// The resolved task without what does not define it, and without what the key leaves out
/// (DEC-0060 5, and the fields no component holds).
fn definition(task: &Task) -> Task {
    let mut task = task.clone();
    task.provenance.clear();
    task.defined.clear();
    task.workflow_steps.clear();
    task.affected_by.clear();
    // What a key holds of the inputs is the files they select, which the oracle compares apart.
    task.inputs.clear();
    task.timeout = None;
    task.retries = None;
    task.resources = None;
    task.reports.clear();
    task.persistent = None;
    task.ready_when = None;
    task.interactive = None;
    task.cache = None;
    task
}

/// The deepest project of `workspace` whose directory holds `path`.
fn owner<'w>(workspace: &'w Workspace, path: &str) -> Option<&'w str> {
    workspace
        .projects
        .iter()
        .filter(|p| p.id == "." || path.starts_with(&format!("{}/", p.id)))
        .max_by_key(|p| if p.id == "." { 0 } else { p.id.len() })
        .map(|p| p.id.as_str())
}

/// The projects `project` depends on, directly or not, by the edges of one state.
fn reached(workspace: &Workspace, project: &str) -> BTreeSet<String> {
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut stack = vec![project.to_owned()];
    while let Some(at) = stack.pop() {
        for edge in workspace.edges.iter().filter(|e| e.from == at) {
            if reached.insert(edge.to.clone()) {
                stack.push(edge.to.clone());
            }
        }
    }
    reached.remove(project);
    reached
}

/// Why something the key of `task` holds changed between the base and the head, or `None`
/// (its needs aside).
fn changed_for_key(
    task: &Task,
    base: &State<'_>,
    head: &State<'_>,
    base_side: &Side,
    head_side: &Side,
) -> Option<String> {
    let Some(base_tasks) = &base.tasks else {
        return Some("the base cannot be resolved".to_owned());
    };
    let Some(before_task) = base_tasks.get(&task.id) else {
        return Some("it did not exist".to_owned());
    };
    if definition(before_task) != definition(task) {
        return Some("its definition".to_owned());
    }
    if base_side.contract.env != head_side.contract.env {
        return Some("[env]".to_owned());
    }
    if base_side.contract.toolchain != head_side.contract.toolchain {
        return Some("[toolchain]".to_owned());
    }
    // The edges: the projects it depends on, on each side.
    let before = reached(base.workspace, &task.project);
    let after = reached(head.workspace, &task.project);
    if before != after {
        return Some("the projects it depends on".to_owned());
    }
    // The files that differ (bytes or mode), from the two maps.
    let differ: Vec<&String> = base
        .files
        .keys()
        .chain(head.files.keys())
        .filter(|path| base.files.get(*path) != head.files.get(*path))
        .collect();
    if differ.is_empty() {
        return None;
    }
    // Manifests, lockfiles, global and environment files are keyed by their bytes alone: the
    // mode (the last byte) is part of a key for the inputs and the files of projects only.
    let bytes_of = |files: &'_ Files, path: &String| -> Option<Vec<u8>> {
        files
            .get(path)
            .map(|b| b.get(..b.len() - 1).unwrap_or_default().to_vec())
    };
    let content: Vec<&String> = differ
        .iter()
        .copied()
        .filter(|path| bytes_of(base.files, path) != bytes_of(head.files, path))
        .collect();
    // Inputs: the files the entries select, on each side, less what an exclusion takes out.
    let (Some(chosen_before), Some(chosen_after)) = (
        selected(base.files, before_task),
        selected(head.files, task),
    ) else {
        return Some("an entry of inputs".to_owned());
    };
    if chosen_before != chosen_after {
        return Some("the files its inputs select".to_owned());
    }
    if let Some(path) = differ.iter().find(|p| chosen_after.contains(p.as_str())) {
        return Some(format!("input {path}"));
    }
    // Manifests and lockfiles of the project, on both sides.
    for workspace in [base.workspace, head.workspace] {
        for project in workspace.projects.iter().filter(|p| p.id == task.project) {
            for manifest in &project.manifests {
                if content.contains(&&manifest.path) {
                    return Some(format!("manifest {}", manifest.path));
                }
                let names = lockfiles(&manifest.ecosystem);
                if let Some(path) = content
                    .iter()
                    .find(|p| names.contains(&p.rsplit('/').next().unwrap_or(p)))
                {
                    return Some(format!("lockfile {path}"));
                }
            }
        }
    }
    // The files of the projects it depends on.
    for path in &differ {
        for workspace in [base.workspace, head.workspace] {
            if owner(workspace, path).is_some_and(|o| before.contains(o) || after.contains(o)) {
                return Some(format!("dependency {path}"));
            }
        }
    }
    // Global files, and the environment files.
    let mut env_files: BTreeSet<String> = BTreeSet::new();
    for side in [base_side, head_side] {
        if let Some(env) = &side.contract.env {
            env_files.extend(env.files.iter().cloned());
        }
    }
    if let Some(env) = &task.env {
        env_files.extend(env.files.iter().cloned());
    }
    for path in &content {
        let tool = path
            .strip_prefix("tools/")
            .is_some_and(|rest| !rest.contains('/') && rest.ends_with(".toml"));
        if path.as_str() == "codebase.lock" || tool || env_files.contains(path.as_str()) {
            return Some(format!("global {path}"));
        }
    }
    None
}

// ----------------------------------------------------------------- the tree

/// A state as a tree: the last byte of each file is its mode.
struct Memory {
    paths: Vec<String>,
    files: Files,
}

impl Memory {
    fn new(files: &Files) -> Self {
        Self {
            paths: files.keys().cloned().collect(),
            files: files.clone(),
        }
    }
}

impl Tree for Memory {
    fn files(&self) -> &[String] {
        &self.paths
    }

    fn stat(&self, path: &str) -> Stat {
        let Some(bytes) = self.files.get(path) else {
            return Stat::Missing;
        };
        let Some((mode, content)) = bytes.split_last() else {
            return Stat::Unreadable("empty".to_owned());
        };
        Stat::File {
            executable: *mode == 1,
            digest: Sum::of(content),
        }
    }
}

/// `files` with the mode of each file as its last byte: executable for about half the paths,
/// and the mode of `flips` the other way round.
fn marked(files: &Files, flips: &[String]) -> Files {
    files
        .iter()
        .map(|(path, bytes)| {
            let natural = path.bytes().fold(0_u8, u8::wrapping_add) % 2 == 0;
            let on = natural != flips.contains(path);
            let mut bytes = bytes.clone();
            bytes.push(u8::from(on));
            (path.clone(), bytes)
        })
        .collect()
}

/// The keys of the tasks of a plan, in its order; `None` for a task with no key.
fn keys(
    side: &Side,
    files: &Files,
    tasks: &[Task],
    platform: Platform,
) -> HashMap<String, Option<Sum>> {
    let tree = Memory::new(files);
    let inherited: Environment = Vec::new();
    let setup = Setup::new(
        platform,
        &side.contract,
        &side.workspace,
        &tree,
        Sum::of(b"toolchain"),
        &inherited,
        System::Unix,
    );
    let mut out: HashMap<String, Option<Sum>> = HashMap::new();
    for task in tasks {
        let gathered = setup.gather(task, &out);
        out.insert(task.id.clone(), gathered.components.as_ref().map(key));
    }
    out
}

/// How many tasks a case compared.
#[derive(Default)]
struct Seen {
    equal: usize,
    different: usize,
}

/// One case: `Err` names the first violation, `Ok(None)` a case the head cannot plan.
fn check(case: &Case) -> Result<Option<Seen>, String> {
    let head_side = Side::new(&case.head)?;
    let head_sources = head_side.sources();
    let head = head_side.repository(&head_sources);
    let Ok(head_tasks) = resolve(&head) else {
        return Ok(None);
    };
    let targets = task_names(&head_tasks);
    let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
    let Ok(head_plan) = plan(&head, &targets) else {
        return Ok(None);
    };
    let base_side = Side::new(&case.base)?;
    let base_sources = base_side.sources();
    let base_repository = base_side.repository(&base_sources);
    let base_plan = plan(&base_repository, &targets).ok();
    let base_tasks = resolve(&base_repository).ok();

    // The modes: a few files of the head are the other way round.
    let mut rng = Rng::new(case.seed ^ 0x6d6f_6465);
    let paths: Vec<String> = case.head.keys().cloned().collect();
    let mut flips = Vec::new();
    if rng.chance(40) {
        for _ in 0..(1 + rng.below(2)) {
            if let Some(path) = rng.pick(&paths) {
                flips.push(path.clone());
            }
        }
    }
    let base_files = marked(&case.base, &[]);
    let head_files = marked(&case.head, &flips);

    let platform = Platform::from_id("linux-x64-gnu").ok_or("no platform")?;
    let head_keys = keys(&head_side, &head_files, &head_plan.tasks, platform);
    let Some(base_plan) = base_plan else {
        return Ok(Some(Seen::default()));
    };
    let base_keys = keys(&base_side, &base_files, &base_plan.tasks, platform);

    let base_state = State {
        files: &base_files,
        workspace: &base_side.workspace,
        tasks: base_tasks.map(|tasks| tasks.iter().map(|t| (t.id.clone(), t.clone())).collect()),
    };
    let head_state = State {
        files: &head_files,
        workspace: &head_side.workspace,
        tasks: None,
    };
    let mut seen = Seen::default();
    for task in &head_plan.tasks {
        let (Some(Some(after)), Some(Some(before))) =
            (head_keys.get(&task.id), base_keys.get(&task.id))
        else {
            continue;
        };
        let reason = changed_for_key(task, &base_state, &head_state, &base_side, &head_side)
            .or_else(|| {
                task.needs
                    .iter()
                    .find(|need| base_keys.get(*need) != head_keys.get(*need))
                    .map(|need| format!("the key of {need}"))
            });
        match (before == after, reason) {
            (true, Some(why)) => {
                return Err(format!("{} has the same key, but {why} changed", task.id));
            }
            (false, None) => {
                return Err(format!(
                    "{} has another key, but nothing it reads changed",
                    task.id
                ));
            }
            (true, None) => seen.equal += 1,
            (false, Some(_)) => seen.different += 1,
        }
    }
    Ok(Some(seen))
}

fn show(files: &Files) -> String {
    files
        .iter()
        .map(|(path, bytes)| format!("{path}: {:?}\n", String::from_utf8_lossy(bytes)))
        .collect()
}

/// The property over the generated cases: the first violation, with its seed and repositories,
/// or how many valid cases and comparisons were made.
fn property() -> Result<(usize, Seen), String> {
    let mut valid = 0;
    let mut total = Seen::default();
    let mut seed = 0;
    while valid < CASES && seed < SEEDS {
        let case = case(seed);
        match check(&case) {
            Ok(Some(seen)) => {
                valid += 1;
                total.equal += seen.equal;
                total.different += seen.different;
            }
            Ok(None) => {}
            Err(why) => {
                return Err(format!(
                    "seed {seed}: {why}\n--- base\n{}\n--- head\n{}",
                    show(&case.base),
                    show(&case.head)
                ));
            }
        }
        seed += 1;
    }
    if valid < CASES {
        return Err(format!("only {valid} valid cases in {seed} seeds"));
    }
    Ok((valid, total))
}

#[test]
fn the_key_agrees_with_the_oracle_on_two_thousand_generated_repositories() {
    match property() {
        Ok((valid, seen)) => {
            // Not trivial: keys that stay equal, and keys that change.
            assert!(seen.equal > 500, "{} equal keys", seen.equal);
            assert!(seen.different > 500, "{} different keys", seen.different);
            eprintln!(
                "{valid} cases: {} tasks with the same key, {} with another",
                seen.equal, seen.different
            );
        }
        Err(why) => panic!("{why}"),
    }
}

fn fails_with(which: fault::Fault) -> String {
    fault::set(Some(which));
    let result = property();
    fault::set(None);
    match result {
        Ok((valid, _)) => panic!("{which:?}: the property holds on {valid} cases"),
        Err(why) => {
            let first = why.lines().next().unwrap_or_default().to_owned();
            eprintln!("{which:?}: {first}");
            first
        }
    }
}

#[test]
fn the_property_fails_without_the_dependency_projects() {
    let why = fails_with(fault::Fault::DropDepProjects);
    assert!(why.contains("same key"), "{why}");
    assert!(why.contains("dependency"), "{why}");
}

#[test]
fn the_property_fails_when_the_exclusions_are_ignored() {
    let why = fails_with(fault::Fault::IgnoreExclusions);
    assert!(why.contains("another key"), "{why}");
}

#[test]
fn the_property_fails_without_the_executable_bit() {
    let why = fails_with(fault::Fault::DropExecutableBit);
    assert!(why.contains("same key"), "{why}");
}
