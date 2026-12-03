//! Milestone J3 acceptance check of MIS-0039: the tasks `--affected` reports are a superset of
//! the tasks whose inputs, definition or needed tasks really changed, on generated repositories.
//!
//! Each case is a repository generated from a fixed seed (`support/generate.rs`) at a base
//! state and a head state, as maps of a path to its bytes. For every task of the head that the
//! crate does **not** report affected, an oracle written here from the two maps (not from the
//! list of changed paths, and not with the crate's glob matcher) checks that nothing it could
//! read changed: its resolved definition, every file an entry of its `inputs` could match
//! (exclusions ignored: the merge of layers may drop them), its project's manifests, the
//! lockfiles of its ecosystems, the files of the projects it depends on, the global files,
//! `[env]` and `[toolchain]`; and that every task it needs is unaffected. The plan of
//! `--affected` is also a part of the plan of every task, in its order. A failure prints the
//! seed.

#[path = "support/generate.rs"]
mod generate;

use std::collections::{BTreeMap, BTreeSet};

use codebase_model::Workspace;
use codebase_plan::{
    Analysis, Base, Change, ReasonKind, Task, analyse, plan, plan_affected, resolve,
};
use generate::{Case, Files, Side, case, changed, every_file_changed, task_names};

/// The number of valid cases the property needs (a generated contract that the head cannot
/// plan, a `needs` to a task a project does not have for one, is skipped).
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

// ----------------------------------------------------------------- the oracle

/// The facts of one state the oracle reads.
struct State<'a> {
    files: &'a Files,
    workspace: &'a Workspace,
    tasks: Option<BTreeMap<String, Task>>,
}

/// The resolved task without what does not define it.
fn definition(task: &Task) -> Task {
    let mut task = task.clone();
    task.provenance.clear();
    task.defined.clear();
    task.workflow_steps.clear();
    task.affected_by.clear();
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

/// Why the task `task` of the head must be affected, or `None` when nothing it can read
/// changed (its needs aside).
fn must_be_affected(
    task: &Task,
    base: &State<'_>,
    head: &State<'_>,
    base_side: &Side,
    head_side: &Side,
) -> Option<String> {
    let Some(base_tasks) = &base.tasks else {
        return Some("the base cannot be resolved".to_owned());
    };
    match base_tasks.get(&task.id) {
        Some(before) if *before == definition(task) => {}
        _ => return Some("its definition".to_owned()),
    }
    if base_side.contract.env != head_side.contract.env {
        return Some("[env]".to_owned());
    }
    if base_side.contract.toolchain != head_side.contract.toolchain {
        return Some("[toolchain]".to_owned());
    }
    // The files that differ, from the two maps.
    let differ: Vec<&String> = base
        .files
        .keys()
        .chain(head.files.keys())
        .filter(|path| base.files.get(*path) != head.files.get(*path))
        .collect();
    if differ.is_empty() {
        return None;
    }
    // Inputs: every entry but the exclusions could be read.
    let positive: Vec<&String> = task.inputs.iter().filter(|e| !e.starts_with('!')).collect();
    if positive.is_empty() {
        return Some("no inputs".to_owned());
    }
    for entry in positive {
        let Some(glob) = rooted(&task.project, entry) else {
            return Some(format!("the entry {entry}"));
        };
        if let Some(path) = differ.iter().find(|p| could_match(&glob, p)) {
            return Some(format!("input {entry}: {path}"));
        }
    }
    // Manifests and lockfiles of the project, on both sides.
    for workspace in [base.workspace, head.workspace] {
        for project in workspace.projects.iter().filter(|p| p.id == task.project) {
            for manifest in &project.manifests {
                if differ.contains(&&manifest.path) {
                    return Some(format!("manifest {}", manifest.path));
                }
                let names = lockfiles(&manifest.ecosystem);
                if let Some(path) = differ
                    .iter()
                    .find(|p| names.contains(&p.rsplit('/').next().unwrap_or(p)))
                {
                    return Some(format!("lockfile {path}"));
                }
            }
        }
    }
    // The projects it depends on, directly or not, on either side.
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut stack = vec![task.project.clone()];
    while let Some(at) = stack.pop() {
        for workspace in [base.workspace, head.workspace] {
            for edge in workspace.edges.iter().filter(|e| e.from == at) {
                if reached.insert(edge.to.clone()) {
                    stack.push(edge.to.clone());
                }
            }
        }
    }
    reached.remove(&task.project);
    for path in &differ {
        for workspace in [base.workspace, head.workspace] {
            if owner(workspace, path).is_some_and(|o| reached.contains(o)) {
                return Some(format!("dependency {path}"));
            }
        }
    }
    // Global files.
    let mut env_files: BTreeSet<String> = BTreeSet::new();
    for side in [base_side, head_side] {
        if let Some(env) = &side.contract.env {
            env_files.extend(env.files.iter().cloned());
        }
    }
    if let Some(env) = &task.env {
        env_files.extend(env.files.iter().cloned());
    }
    for path in &differ {
        let tool = path
            .strip_prefix("tools/")
            .is_some_and(|rest| !rest.contains('/') && rest.ends_with(".toml"));
        if path.as_str() == "codebase.lock" || tool || env_files.contains(path.as_str()) {
            return Some(format!("global {path}"));
        }
    }
    None
}

/// What one case shows: `Err` names the first violation of the property.
fn check(case: &Case) -> Result<Option<Analysis>, String> {
    let head_side = Side::new(&case.head)?;
    let head_sources = head_side.sources();
    let head = head_side.repository(&head_sources);
    let Ok(head_tasks) = resolve(&head) else {
        return Ok(None);
    };
    let targets = task_names(&head_tasks);
    let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
    let Ok(full) = plan(&head, &targets) else {
        return Ok(None);
    };
    let base_side = Side::new(&case.base)?;
    let base_sources = base_side.sources();
    let base_repository = base_side.repository(&base_sources);
    let changed = changed(&case.base, &case.head);
    let analysis = analyse(&head, &Base::Repository(base_repository), &changed)
        .map_err(|e| format!("analyse: {e:?}"))?;

    // The property.
    let base_state = State {
        files: &case.base,
        workspace: &base_side.workspace,
        tasks: resolve(&base_repository).ok().map(|tasks| {
            tasks
                .iter()
                .map(|t| (t.id.clone(), definition(t)))
                .collect()
        }),
    };
    let head_state = State {
        files: &case.head,
        workspace: &head_side.workspace,
        tasks: None,
    };
    for task in &head_tasks {
        if let Some(reasons) = analysis.reasons.get(&task.id) {
            // One reason per kind, sorted.
            let kinds: Vec<ReasonKind> = reasons.iter().map(|r| r.kind).collect();
            let mut sorted = kinds.clone();
            sorted.sort();
            sorted.dedup();
            if reasons.is_empty() || kinds != sorted {
                return Err(format!("{}: reasons {kinds:?}", task.id));
            }
            continue;
        }
        if let Some(why) = must_be_affected(task, &base_state, &head_state, &base_side, &head_side)
        {
            return Err(format!(
                "{} is not reported affected, but {why} changed",
                task.id
            ));
        }
        if let Some(need) = task
            .needs
            .iter()
            .find(|n| analysis.reasons.contains_key(*n))
        {
            return Err(format!(
                "{} is not reported affected, but it needs {need}, which is",
                task.id
            ));
        }
    }

    // The plan of `--affected` is a part of the plan of every task, in its order.
    let change = Change {
        base: "base",
        merge_base: "m",
        head: "h",
        changed: &changed,
    };
    let affected = plan_affected(&head, &Base::Repository(base_repository), &change, &targets)
        .map_err(|e| format!("plan_affected: {e:?}"))?;
    let full_ids: Vec<&str> = full.tasks.iter().map(|t| t.id.as_str()).collect();
    let ids: Vec<&str> = affected.tasks.iter().map(|t| t.id.as_str()).collect();
    let kept: Vec<&str> = full_ids
        .iter()
        .copied()
        .filter(|id| ids.contains(id))
        .collect();
    if kept != ids {
        return Err(format!("the plan {ids:?} is not a part of {full_ids:?}"));
    }
    for task in &affected.tasks {
        let reported = analysis.reasons.get(&task.id);
        if reported.map(Vec::as_slice) != Some(&task.affected_by[..])
            && !task.affected_by.is_empty()
        {
            return Err(format!(
                "{}: reasons differ between analyse and the plan",
                task.id
            ));
        }
    }
    Ok(Some(analysis))
}

#[test]
fn the_affected_tasks_are_a_superset_of_what_changed() {
    let mut valid = 0;
    let mut affected_some = 0;
    let mut spared_some = 0;
    let mut seed = 0;
    while valid < CASES && seed < SEEDS {
        let case = case(seed);
        match check(&case) {
            Ok(Some(analysis)) => {
                valid += 1;
                if !analysis.reasons.is_empty() {
                    affected_some += 1;
                }
                let head = Side::new(&case.head).ok();
                let total = head
                    .as_ref()
                    .and_then(|side| {
                        let sources = side.sources();
                        resolve(&side.repository(&sources)).ok().map(|t| t.len())
                    })
                    .unwrap_or(0);
                if analysis.reasons.len() < total {
                    spared_some += 1;
                }
            }
            Ok(None) => {}
            Err(why) => panic!(
                "seed {seed}: {why}\n--- base\n{}\n--- head\n{}",
                show(&case.base),
                show(&case.head)
            ),
        }
        seed += 1;
    }
    assert!(valid >= CASES, "only {valid} valid cases in {seed} seeds");
    // The cases are not all trivial: some affect tasks, some leave tasks out.
    assert!(affected_some > CASES / 4, "{affected_some}");
    assert!(spared_some > CASES / 10, "{spared_some}");
    eprintln!(
        "{valid} cases from {seed} seeds: {affected_some} with affected tasks, {spared_some} with tasks left out"
    );
}

fn show(files: &Files) -> String {
    files
        .iter()
        .map(|(path, bytes)| format!("{path}:\n{}", String::from_utf8_lossy(bytes)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A head equal to the base: no task is affected.
#[test]
fn no_change_affects_no_task() {
    let mut valid = 0;
    for seed in 0..500 {
        let base = case(seed).base;
        let same = Case {
            seed,
            base: base.clone(),
            head: base,
        };
        match check(&same) {
            Ok(Some(analysis)) => {
                valid += 1;
                assert!(
                    analysis.reasons.is_empty(),
                    "seed {seed}: {:?}",
                    analysis.reasons
                );
            }
            Ok(None) => {}
            Err(why) => panic!("seed {seed}: {why}"),
        }
    }
    assert!(valid > 100, "{valid}");
}

/// Every file changed: every task is affected.
#[test]
fn every_file_changed_affects_every_task() {
    let mut valid = 0;
    for seed in 0..500 {
        let base = case(seed).base;
        let all = Case {
            seed,
            head: every_file_changed(&base),
            base,
        };
        let head = match Side::new(&all.head) {
            Ok(side) => side,
            Err(why) => panic!("seed {seed}: {why}"),
        };
        let sources = head.sources();
        let Ok(tasks) = resolve(&head.repository(&sources)) else {
            continue;
        };
        match check(&all) {
            Ok(Some(analysis)) => {
                valid += 1;
                let ids: BTreeSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
                let affected: BTreeSet<&str> =
                    analysis.reasons.keys().map(String::as_str).collect();
                assert_eq!(affected, ids, "seed {seed}");
            }
            Ok(None) => {}
            Err(why) => panic!("seed {seed}: {why}"),
        }
    }
    assert!(valid > 100, "{valid}");
}
