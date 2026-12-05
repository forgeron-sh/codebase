//! The tasks a change can reach (`--affected`, design/06 section 9, MIS-0039): never fewer
//! than the tasks whose inputs, definition or needed tasks really changed (DEC-0055).
//!
//! The function is pure: it takes the repository at `HEAD`, the repository at the merge base
//! (or why it cannot be compared) and the changed paths, which the binary reads with `git`.
//! Every rule gives a superset; a reason is recorded for each.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use codebase_model::contract::Contract;
use codebase_model::{Project, Workspace, dir_of, glob_matches, join};

use codebase_rules::when::WhenValues;

use crate::graph::{self, Keep};
use crate::types::{Affected, Error, Plan, Reason, ReasonKind, Task};
use crate::{Repository, resolve};

/// The repository at the merge base, or why it cannot be compared with `HEAD` (rule 6: every
/// task is then affected).
#[derive(Clone, Copy, Debug)]
pub enum Base<'a> {
    Repository(Repository<'a>),
    Everything(&'a str),
}

/// What was compared, for the JSON form.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    /// The revision as given.
    pub base: &'a str,
    /// The full id of the merge base.
    pub merge_base: &'a str,
    /// The full id of `HEAD`.
    pub head: &'a str,
    /// The changed paths, relative to the root of the repository.
    pub changed: &'a [String],
}

/// The affected tasks of the repository at `HEAD`, each with its reasons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Task id to its reasons, one per kind, sorted by kind. A task that is not affected is
    /// absent.
    pub reasons: BTreeMap<String, Vec<Reason>>,
    /// Why every task is affected (rule 6), when it applies.
    pub everything: Option<String>,
}

/// The lockfiles of each ecosystem the model reads, by file name. The model reads no
/// lockfile, so the whole file counts, wherever it is, for every project of the ecosystem.
/// The task key reads the same names ([`lockfile_names`], MIS-0054).
const LOCKFILES: [(&str, &[&str]); 2] = [
    ("cargo", &["Cargo.lock"]),
    (
        "npm",
        &[
            "package-lock.json",
            "npm-shrinkwrap.json",
            "yarn.lock",
            "pnpm-lock.yaml",
            "bun.lock",
            "bun.lockb",
        ],
    ),
];

/// The file names of the lockfiles of one ecosystem (`cargo`, `npm`); none for another.
#[must_use]
pub fn lockfile_names(ecosystem: &str) -> &'static [&'static str] {
    LOCKFILES
        .iter()
        .find(|(name, _)| *name == ecosystem)
        .map_or(&[], |(_, names)| *names)
}

/// The lock of the repository: a change of it is global (rule 4).
pub const LOCK_FILE: &str = "codebase.lock";

/// The file name of a path.
#[must_use]
pub fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Whether `path` is the manifest of a tool, `tools/<name>.toml`.
#[must_use]
pub fn is_tool_manifest(path: &str) -> bool {
    path.strip_prefix("tools/")
        .is_some_and(|rest| !rest.contains('/') && rest.ends_with(".toml"))
}

/// A path written in the contract, as the changed paths are written: no `./`, no `..`.
fn normal(path: &str) -> Option<String> {
    join(".", path)
}

/// How an entry of `inputs` is matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputPattern {
    /// The entry is an exclusion (`!glob`): it can only remove paths. The glob, relative to
    /// the root of the repository, is given when the matcher reads it.
    Exclusion(Option<String>),
    /// A glob relative to the root of the repository.
    Glob(String),
    /// An entry the matcher cannot read: any changed path may be read through it.
    Unsupported,
}

/// The characters of a glob the matcher of the model does not read.
const UNSUPPORTED: [char; 5] = ['{', '}', '[', ']', '\\'];

/// How the entry `entry` of a task of the project `project` is matched. The one reading of
/// `inputs` that `--affected` and the task key share (MIS-0054).
#[must_use]
pub fn input_pattern(project: &str, entry: &str) -> InputPattern {
    if let Some(excluded) = entry.strip_prefix('!') {
        return InputPattern::Exclusion(match input_pattern(project, excluded) {
            InputPattern::Glob(glob) => Some(glob),
            InputPattern::Exclusion(_) | InputPattern::Unsupported => None,
        });
    }
    if entry.is_empty()
        || entry.starts_with('^')
        || entry.starts_with('@')
        || entry.contains(UNSUPPORTED)
    {
        return InputPattern::Unsupported;
    }
    // A `..` after a segment with a glob character cannot be resolved as text.
    let mut globbed = false;
    for segment in entry.split('/') {
        if segment == ".." && globbed {
            return InputPattern::Unsupported;
        }
        globbed |= segment.contains(['*', '?']);
    }
    let joined = match entry.strip_prefix('/') {
        Some(rooted) => join(".", rooted),
        None => join(project, entry),
    };
    joined.map_or(InputPattern::Unsupported, InputPattern::Glob)
}

/// Whether the glob `glob` matches `path`, or a path under it: an entry that names a
/// directory reaches the files in it.
#[must_use]
pub fn input_reaches(glob: &str, path: &str) -> bool {
    glob_matches(glob, path) || glob_matches(&format!("{glob}/**"), path)
}

/// The reason `kind` for the changed paths `paths`, sorted: the first and how many.
fn by_paths<'p>(kind: ReasonKind, paths: impl IntoIterator<Item = &'p str>) -> Option<Reason> {
    let mut first = None;
    let mut count: u32 = 0;
    for path in paths {
        if first.is_none() {
            first = Some(path.to_owned());
        }
        count = count.saturating_add(1);
    }
    first.map(|path| Reason {
        kind,
        path: Some(path),
        count: Some(count),
        task: None,
        entry: None,
    })
}

fn bare(kind: ReasonKind) -> Reason {
    Reason {
        kind,
        path: None,
        count: None,
        task: None,
        entry: None,
    }
}

fn with_entry(kind: ReasonKind, entry: &str) -> Reason {
    Reason {
        entry: Some(entry.to_owned()),
        ..bare(kind)
    }
}

/// The projects of a model by id, and the deepest one that holds a path.
pub struct Owners<'w> {
    by_id: HashMap<&'w str, &'w Project>,
}

impl<'w> Owners<'w> {
    #[must_use]
    pub fn new(workspace: &'w Workspace) -> Self {
        Self {
            by_id: workspace
                .projects
                .iter()
                .map(|p| (p.id.as_str(), p))
                .collect(),
        }
    }

    /// The deepest project whose directory contains `path`.
    #[must_use]
    pub fn owner(&self, path: &str) -> Option<&'w str> {
        let mut dir = dir_of(path);
        loop {
            if let Some(project) = self.by_id.get(dir) {
                return Some(project.id.as_str());
            }
            if dir == "." {
                return None;
            }
            dir = dir_of(dir);
        }
    }
}

/// The resolved task without what does not define it: where it is written and the steps that
/// select it.
fn definition(task: &Task) -> Task {
    let mut task = task.clone();
    task.provenance.clear();
    task.defined.clear();
    task.workflow_steps.clear();
    task.affected_by.clear();
    task
}

/// The facts of one side of the comparison.
struct Side<'a> {
    contract: &'a Contract,
    workspace: &'a Workspace,
    owners: Owners<'a>,
}

impl<'a> Side<'a> {
    fn new(repository: &Repository<'a>) -> Self {
        Self {
            contract: repository.contract,
            workspace: repository.workspace,
            owners: Owners::new(repository.workspace),
        }
    }
}

/// What rule 3 finds for one project.
#[derive(Default)]
struct ProjectHits {
    manifest: Option<Reason>,
    lockfile: Option<Reason>,
    dependency: Option<Reason>,
}

/// The projects each project depends on directly, by the project edges of the models given
/// (`--affected` reads those of both sides, the task key those of `HEAD`).
#[must_use]
pub fn project_dependencies<'w>(
    workspaces: &[&'w Workspace],
) -> HashMap<&'w str, BTreeSet<&'w str>> {
    let mut dependencies: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for workspace in workspaces {
        for edge in &workspace.edges {
            dependencies
                .entry(edge.from.as_str())
                .or_default()
                .insert(edge.to.as_str());
        }
    }
    dependencies
}

/// The projects the project `id` depends on, directly or not, but itself (rule 3).
#[must_use]
pub fn reached_projects<'w>(
    dependencies: &HashMap<&'w str, BTreeSet<&'w str>>,
    id: &'w str,
) -> BTreeSet<&'w str> {
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<&str> = vec![id];
    while let Some(at) = stack.pop() {
        for next in dependencies.get(at).into_iter().flatten() {
            if reached.insert(next) {
                stack.push(next);
            }
        }
    }
    reached.remove(id);
    reached
}

/// Rule 3 for every project of `HEAD`, by the models of both sides.
fn project_hits(sides: &[&Side<'_>], changed: &[&str]) -> HashMap<String, ProjectHits> {
    // The project edges of both sides, and the owners of every changed path.
    let workspaces: Vec<&Workspace> = sides.iter().map(|side| side.workspace).collect();
    let dependencies = project_dependencies(&workspaces);
    let owners: Vec<BTreeSet<&str>> = changed
        .iter()
        .map(|path| sides.iter().filter_map(|s| s.owners.owner(path)).collect())
        .collect();
    let mut out = HashMap::new();
    let Some(head) = sides.first() else {
        return out;
    };
    for project in &head.workspace.projects {
        let id = project.id.as_str();
        let mut manifests: BTreeSet<&str> = BTreeSet::new();
        let mut ecosystems: BTreeSet<&str> = BTreeSet::new();
        for side in sides {
            if let Some(same) = side.owners.by_id.get(id) {
                for manifest in &same.manifests {
                    manifests.insert(manifest.path.as_str());
                    ecosystems.insert(manifest.ecosystem.as_str());
                }
            }
        }
        let lockfiles: BTreeSet<&str> = LOCKFILES
            .iter()
            .filter(|(ecosystem, _)| ecosystems.contains(ecosystem))
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        // The projects it depends on, directly or not, but itself.
        let reached = reached_projects(&dependencies, id);
        let hits = ProjectHits {
            manifest: by_paths(
                ReasonKind::Manifest,
                changed.iter().copied().filter(|p| manifests.contains(p)),
            ),
            lockfile: by_paths(
                ReasonKind::Lockfile,
                changed
                    .iter()
                    .copied()
                    .filter(|p| lockfiles.contains(file_name(p))),
            ),
            dependency: by_paths(
                ReasonKind::DependencyProject,
                changed
                    .iter()
                    .zip(&owners)
                    .filter(|(_, of)| of.iter().any(|o| reached.contains(o)))
                    .map(|(p, _)| *p),
            ),
        };
        out.insert(id.to_owned(), hits);
    }
    out
}

/// The environment files of a contract's `[env]`, as paths of the repository.
fn env_files(contract: &Contract) -> impl Iterator<Item = String> + '_ {
    contract
        .env
        .iter()
        .flat_map(|env| env.files.iter())
        .filter_map(|file| normal(file))
}

/// Rules 1 to 5 for one task.
fn reasons_of(
    task: &Task,
    base: Option<&BTreeMap<&str, Task>>,
    changed: &[&str],
    global: Option<&Reason>,
    hits: Option<&ProjectHits>,
) -> Vec<Reason> {
    let mut out = Vec::new();
    // Rule 5: the definition.
    if let Some(base) = base {
        let same = base
            .get(task.id.as_str())
            .is_some_and(|before| *before == definition(task));
        if !same {
            out.push(bare(ReasonKind::Definition));
        }
    }
    // Rule 4: global, and the task's own environment files.
    let own: BTreeSet<String> = task
        .env
        .iter()
        .flat_map(|env| env.files.iter())
        .filter_map(|file| normal(file))
        .collect();
    let own_reason = by_paths(
        ReasonKind::Global,
        changed.iter().copied().filter(|p| own.contains(*p)),
    );
    match (global, own_reason) {
        (Some(global), Some(own)) => {
            // One reason of the kind: the one whose first path comes first.
            match (&global.path, &own.path) {
                (Some(g), Some(o)) if o < g => out.push(own),
                (None, Some(_)) => out.push(own),
                (Some(_) | None, Some(_) | None) => out.push(global.clone()),
            }
        }
        (Some(global), None) => out.push(global.clone()),
        (None, Some(own)) => out.push(own),
        (None, None) => {}
    }
    // Rule 3.
    if let Some(hits) = hits {
        out.extend(hits.manifest.clone());
        out.extend(hits.lockfile.clone());
        out.extend(hits.dependency.clone());
    }
    // Rules 1 and 2: the inputs.
    let mut globs = Vec::new();
    let mut unsupported = None;
    for entry in &task.inputs {
        match input_pattern(&task.project, entry) {
            InputPattern::Exclusion(_) => {}
            InputPattern::Glob(glob) => globs.push(glob),
            InputPattern::Unsupported => {
                if unsupported.is_none() {
                    unsupported = Some(entry.as_str());
                }
            }
        }
    }
    if !changed.is_empty() {
        if let Some(entry) = unsupported {
            out.push(with_entry(ReasonKind::UnsupportedInput, entry));
        } else if globs.is_empty() {
            out.extend(by_paths(ReasonKind::NoInputs, changed.iter().copied()));
        }
    }
    out.extend(by_paths(
        ReasonKind::Input,
        changed
            .iter()
            .copied()
            .filter(|path| globs.iter().any(|glob| input_reaches(glob, path))),
    ));
    out.sort_by_key(|reason| reason.kind);
    out
}

/// The affected tasks of `head`, given its resolved tasks.
fn analyse_tasks(
    head: &Repository<'_>,
    tasks: &[Task],
    base: &Base<'_>,
    changed: &[String],
) -> Analysis {
    let mut changed: Vec<&str> = changed.iter().map(String::as_str).collect();
    changed.sort_unstable();
    changed.dedup();
    let everything = |why: String| Analysis {
        reasons: tasks
            .iter()
            .map(|t| (t.id.clone(), vec![bare(ReasonKind::Everything)]))
            .collect(),
        everything: Some(why),
    };
    let base_repository = match base {
        Base::Everything(why) => return everything((*why).to_owned()),
        Base::Repository(repository) => repository,
    };
    let base_tasks = match crate::resolve(base_repository) {
        Ok(tasks) => tasks,
        Err(errors) => {
            let first = errors
                .first()
                .map_or_else(String::new, |e| format!(": error[{}]: {}", e.code, e.what));
            return everything(format!(
                "the tasks at the merge base cannot be resolved{first}"
            ));
        }
    };
    let base_by_id: BTreeMap<&str, Task> = base_tasks
        .iter()
        .map(|t| (t.id.as_str(), definition(t)))
        .collect();
    let head_side = Side::new(head);
    let base_side = Side::new(base_repository);

    // Rule 4: what is global for every task.
    let mut global_files: BTreeSet<String> = env_files(head_side.contract).collect();
    global_files.extend(env_files(base_side.contract));
    let global_path = by_paths(
        ReasonKind::Global,
        changed
            .iter()
            .copied()
            .filter(|p| *p == LOCK_FILE || is_tool_manifest(p) || global_files.contains(*p)),
    );
    let global = global_path.or_else(|| {
        if head_side.contract.env != base_side.contract.env {
            Some(with_entry(ReasonKind::Global, "[env]"))
        } else if head_side.contract.toolchain != base_side.contract.toolchain {
            Some(with_entry(ReasonKind::Global, "[toolchain]"))
        } else {
            None
        }
    });

    let hits = project_hits(&[&head_side, &base_side], &changed);
    let mut reasons: BTreeMap<String, Vec<Reason>> = BTreeMap::new();
    for task in tasks {
        let found = reasons_of(
            task,
            Some(&base_by_id),
            &changed,
            global.as_ref(),
            hits.get(&task.project),
        );
        if !found.is_empty() {
            reasons.insert(task.id.clone(), found);
        }
    }

    // Rule 7: a task that needs an affected task, in the order of the plan of every task.
    let order = graph::order_of(tasks);
    let position: HashMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let by_id: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    for id in &order {
        let Some(task) = by_id.get(id.as_str()) else {
            continue;
        };
        let first = task
            .needs
            .iter()
            .filter(|need| reasons.contains_key(need.as_str()))
            .min_by_key(|need| position.get(need.as_str()).copied().unwrap_or(usize::MAX));
        if let Some(need) = first {
            let reason = Reason {
                task: Some(need.clone()),
                ..bare(ReasonKind::Needs)
            };
            let list = reasons.entry(id.clone()).or_default();
            list.push(reason);
            list.sort_by_key(|reason| reason.kind);
        }
    }
    Analysis {
        reasons,
        everything: None,
    }
}

/// The tasks of `head` that the change reaches, each with its reasons (`docs/plan.md`,
/// "Affected tasks"): rules 1 to 7 over the changed paths `changed` and the repository at the
/// merge base `base`.
///
/// # Errors
///
/// The problems of the tasks of `head`, as [`crate::resolve`] reports them. The problems of
/// the merge base are no errors: every task is then affected (rule 6).
pub fn analyse(
    head: &Repository<'_>,
    base: &Base<'_>,
    changed: &[String],
) -> Result<Analysis, Vec<Error>> {
    let tasks = crate::resolve(head)?;
    Ok(analyse_tasks(head, &tasks, base, changed))
}

/// The plan of `targets` with `--affected`: of the tasks the targets select, those
/// [`analyse`] finds affected, and the tasks they need, in the order of [`crate::plan`]. Each
/// affected task carries its reasons; a task planned only because an affected task needs it
/// carries none. The built-in steps of a workflow stay when at least one path changed.
///
/// # Errors
///
/// As for [`crate::plan`] on `head`.
pub fn plan_affected(
    head: &Repository<'_>,
    base: &Base<'_>,
    change: &Change<'_>,
    targets: &[&str],
) -> Result<Plan, Vec<Error>> {
    plan_affected_with(head, base, change, targets, &WhenValues::default())
}

/// [`plan_affected`] with the values the `when` of the steps read (MIS-0051): an instance is
/// `affected` for its `when` when it selects at least one affected task, and a task instance
/// is as affected as the task it is an instance of, with the reasons of that task.
///
/// # Errors
///
/// As for [`crate::plan_with`] on `head`.
pub fn plan_affected_with(
    head: &Repository<'_>,
    base: &Base<'_>,
    change: &Change<'_>,
    targets: &[&str],
    values: &WhenValues,
) -> Result<Plan, Vec<Error>> {
    let tasks = match crate::resolve(head) {
        Ok(tasks) => tasks,
        // The plan reports every problem, those of the targets too.
        Err(errors) => {
            return Err(crate::plan_with(head, targets, values)
                .err()
                .unwrap_or(errors));
        }
    };
    let analysis = analyse_tasks(head, &tasks, base, change.changed);
    let affected: BTreeSet<String> = analysis.reasons.keys().cloned().collect();
    let keep = Keep {
        affected: &affected,
        builtins: !change.changed.is_empty(),
    };
    let mut plan = graph::plan(
        head,
        resolve::tasks(head),
        targets,
        Some(&keep),
        (values, codebase_rules::when::PLAN_DEADLINE),
    )?;
    let position: HashMap<String, usize> = plan
        .tasks
        .iter()
        .enumerate()
        .map(|(i, t)| (t.id.clone(), i))
        .collect();
    for task in &mut plan.tasks {
        // A task instance has the reasons of the task it is an instance of.
        let own = if task.matrix.is_empty() {
            task.id.clone()
        } else {
            format!("{}#{}", task.project, task.name)
        };
        let Some(reasons) = analysis.reasons.get(&own) else {
            continue;
        };
        task.affected_by = reasons.clone();
        // The first affected task it needs, in the order of this plan.
        let first = task
            .needs
            .iter()
            .filter(|need| affected.contains(*need))
            .min_by_key(|need| position.get(*need).copied().unwrap_or(usize::MAX))
            .cloned();
        for reason in &mut task.affected_by {
            if reason.kind == ReasonKind::Needs {
                reason.task.clone_from(&first);
            }
        }
    }
    let mut changed = change.changed.to_vec();
    changed.sort();
    changed.dedup();
    plan.affected = Some(Affected {
        base: change.base.to_owned(),
        merge_base: change.merge_base.to_owned(),
        head: change.head.to_owned(),
        changed,
        everything: analysis.everything,
    });
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::{InputPattern, input_pattern, input_reaches, is_tool_manifest};

    fn glob(project: &str, entry: &str) -> Option<String> {
        match input_pattern(project, entry) {
            InputPattern::Glob(glob) => Some(glob),
            InputPattern::Exclusion(_) | InputPattern::Unsupported => None,
        }
    }

    #[test]
    fn entries() {
        assert_eq!(
            glob("packages/a", "src/**").as_deref(),
            Some("packages/a/src/**")
        );
        assert_eq!(
            glob("packages/a", "/shared/x.json").as_deref(),
            Some("shared/x.json")
        );
        assert_eq!(glob(".", "src/*.rs").as_deref(), Some("src/*.rs"));
        assert_eq!(
            glob("packages/a", "../b/src").as_deref(),
            Some("packages/b/src")
        );
        assert_eq!(
            input_pattern("a", "!src/gen/**"),
            InputPattern::Exclusion(Some("a/src/gen/**".to_owned()))
        );
        // An exclusion the matcher cannot read is still an exclusion for `--affected`.
        assert_eq!(
            input_pattern("a", "!src/{a,b}"),
            InputPattern::Exclusion(None)
        );
        for entry in [
            "^:outputs",
            "@file:sources",
            "src/{a,b}.rs",
            "src/[ab].rs",
            "",
            "src/**/../x",
            "../../../x",
        ] {
            assert!(
                matches!(input_pattern("a/b", entry), InputPattern::Unsupported),
                "{entry}"
            );
        }
    }

    #[test]
    fn a_directory_reaches_its_files() {
        assert!(input_reaches("packages/a/src", "packages/a/src/x.ts"));
        assert!(input_reaches("packages/a/src/**", "packages/a/src/x/y.ts"));
        assert!(!input_reaches("packages/a/src/*.ts", "packages/a/lib/x.ts"));
    }

    #[test]
    fn tool_manifests() {
        assert!(is_tool_manifest("tools/node.toml"));
        assert!(!is_tool_manifest("tools/a/node.toml"));
        assert!(!is_tool_manifest("x/tools/node.toml"));
    }
}
