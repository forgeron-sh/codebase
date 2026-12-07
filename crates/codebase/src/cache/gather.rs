//! The components of the key of one task (DEC-0060 4), made from the contract, the workspace
//! model and the files of a [`Tree`]. Pure: the environment, the tree and the toolchain
//! identity are given, nothing is read from the process.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use codebase_cache::key::report::{NoKey, Warning, codes};
use codebase_cache::key::{
    Command, Components, EnvHashed, FileEntry, InputFile, Link, Named, Options, Segment, Sum,
    file_list_digest,
};
use codebase_model::contract::{Contract, Network};
use codebase_model::{Project, Workspace};
use codebase_plan::{
    InputPattern, LOCK_FILE, Owners, Task, file_name, input_pattern, input_reaches,
    is_tool_manifest, lockfile_names, project_dependencies, reached_projects,
};
use codebase_run::parse_run;
use codebase_tools::Platform;

use super::tree::{Stat, Tree};
use crate::exec::{
    Environment, System, env_file_path, hashed_values, matrix_variable, passed_names,
};

/// Faults the tests put in the gathering, to show that the property of `key_vs_affected` fails
/// without what each takes out (MIS-0054 J5).
#[cfg(test)]
pub(crate) mod fault {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Fault {
        /// `dep_projects` is left empty.
        DropDepProjects,
        /// `!` entries of `inputs` select nothing out.
        IgnoreExclusions,
        /// The executable bit of a selected file is read as unset.
        DropExecutableBit,
    }

    thread_local! {
        static ON: Cell<Option<Fault>> = const { Cell::new(None) };
    }

    pub(crate) fn set(fault: Option<Fault>) {
        ON.with(|on| on.set(fault));
    }

    pub(crate) fn is(fault: Fault) -> bool {
        ON.with(|on| on.get()) == Some(fault)
    }
}

/// What is known about a task once its files are read.
pub(crate) struct Gathered {
    /// The components, when the task has a key.
    pub(crate) components: Option<Components>,
    /// Why it has none.
    pub(crate) no_key: Option<NoKey>,
    /// `CBK-0602`, for the inputs that matched no file.
    pub(crate) warnings: Vec<Warning>,
}

impl Gathered {
    fn keyless(no_key: NoKey, warnings: Vec<Warning>) -> Self {
        Self {
            components: None,
            no_key: Some(no_key),
            warnings,
        }
    }
}

/// The files of the projects a key holds, besides the inputs.
struct ProjectFiles {
    dep_projects: Vec<Named>,
    manifests: Vec<Named>,
    lockfiles: Vec<Named>,
    global: Vec<Named>,
}

fn no_key(code: &str, kind: &str, reason: String) -> NoKey {
    NoKey {
        code: code.to_owned(),
        kind: kind.to_owned(),
        reason,
    }
}

/// What the workspace and the listing of the files say that every task of the plan shares:
/// the projects, the edges between them, the files each project owns, the lockfiles and the
/// global files. Made once for a listing (MIS-0067: a run that keeps its listing across hits
/// keeps this too, instead of walking every file for each key).
#[derive(Clone)]
pub(crate) struct Layout<'a> {
    projects: HashMap<&'a str, &'a Project>,
    dependencies: HashMap<&'a str, BTreeSet<&'a str>>,
    /// The files of each project, those it owns (the deepest project that holds them).
    owned: HashMap<&'a str, Vec<String>>,
    /// The files that are a lockfile of an ecosystem, by ecosystem.
    lockfiles: HashMap<&'static str, Vec<String>>,
    /// `codebase.lock` and the manifests of `tools/`, as listed.
    global: Vec<String>,
}

impl<'a> Layout<'a> {
    /// The layout of `files`, the paths git lists, in `workspace`.
    pub(crate) fn new(workspace: &'a Workspace, files: &[String]) -> Self {
        let owners = Owners::new(workspace);
        let mut owned: HashMap<&'a str, Vec<String>> = HashMap::new();
        let mut global = Vec::new();
        for path in files {
            if let Some(owner) = owners.owner(path) {
                owned.entry(owner).or_default().push(path.clone());
            }
            if path == LOCK_FILE || is_tool_manifest(path) {
                global.push(path.clone());
            }
        }
        let mut lockfiles: HashMap<&'static str, Vec<String>> = HashMap::new();
        for project in &workspace.projects {
            for manifest in &project.manifests {
                for name in lockfile_names(&manifest.ecosystem) {
                    lockfiles.entry(name).or_default();
                }
            }
        }
        for path in files {
            if let Some(found) = lockfiles.get_mut(file_name(path)) {
                found.push(path.clone());
            }
        }
        Self {
            projects: workspace
                .projects
                .iter()
                .map(|p| (p.id.as_str(), p))
                .collect(),
            dependencies: project_dependencies(&[workspace]),
            owned,
            lockfiles,
            global,
        }
    }
}

/// What every task of the plan shares.
pub(crate) struct Setup<'a> {
    pub(crate) platform: Platform,
    pub(crate) contract: &'a Contract,
    pub(crate) tree: &'a dyn Tree,
    pub(crate) toolchain: Sum,
    pub(crate) inherited: &'a Environment,
    pub(crate) system: System,
    layout: Cow<'a, Layout<'a>>,
    lists: RefCell<HashMap<String, Result<Sum, String>>>,
}

impl<'a> Setup<'a> {
    pub(crate) fn new(
        platform: Platform,
        contract: &'a Contract,
        workspace: &'a Workspace,
        tree: &'a dyn Tree,
        toolchain: Sum,
        inherited: &'a Environment,
        system: System,
    ) -> Self {
        let layout = Layout::new(workspace, tree.files());
        Self::with_layout(
            platform,
            contract,
            Cow::Owned(layout),
            tree,
            toolchain,
            inherited,
            system,
        )
    }

    /// As [`new`](Self::new), with the layout of the listing of `tree` made already.
    pub(crate) fn with_layout(
        platform: Platform,
        contract: &'a Contract,
        layout: Cow<'a, Layout<'a>>,
        tree: &'a dyn Tree,
        toolchain: Sum,
        inherited: &'a Environment,
        system: System,
    ) -> Self {
        Self {
            platform,
            contract,
            tree,
            toolchain,
            inherited,
            system,
            layout,
            lists: RefCell::new(HashMap::new()),
        }
    }

    /// The components of `task`, given the keys of the tasks before it in the plan.
    pub(crate) fn gather(&self, task: &Task, keys: &HashMap<String, Option<Sum>>) -> Gathered {
        let mut warnings = Vec::new();
        let selected = match self.select(task, &mut warnings) {
            Ok(selected) => selected,
            Err(reason) => return Gathered::keyless(reason, warnings),
        };
        let command = match command(task, self.platform) {
            Ok(command) => command,
            Err(reason) => return Gathered::keyless(reason, warnings),
        };
        let env_files = match self.env_files(task) {
            Ok(files) => files,
            Err(reason) => return Gathered::keyless(reason, warnings),
        };
        let (inputs, input_symlinks) = match self.read_inputs(&selected) {
            Ok(read) => read,
            Err(reason) => return Gathered::keyless(reason, warnings),
        };
        let mut dep_keys = Vec::new();
        for need in &task.needs {
            match keys.get(need) {
                Some(Some(key)) => dep_keys.push(Named {
                    name: need.clone(),
                    digest: *key,
                }),
                Some(None) | None => {
                    return Gathered::keyless(
                        no_key(
                            codes::NEEDS_KEYLESS,
                            "needs",
                            format!("{} needs {need}, which has no key", task.id),
                        ),
                        warnings,
                    );
                }
            }
        }
        let ProjectFiles {
            dep_projects,
            manifests,
            lockfiles,
            global,
        } = match self.project_files(task) {
            Ok(files) => files,
            Err(reason) => return Gathered::keyless(reason, warnings),
        };
        #[cfg(test)]
        let dep_projects = if fault::is(fault::Fault::DropDepProjects) {
            Vec::new()
        } else {
            dep_projects
        };
        let scopes = [self.contract.env.as_ref(), task.env.as_ref()];
        let mut env_hashed: Vec<EnvHashed> = hashed_values(self.inherited, &scopes, self.system)
            .into_iter()
            .map(|(name, value)| EnvHashed {
                name,
                value: value.map(|value| Sum::of(value.as_encoded_bytes())),
            })
            .collect();
        for (axis, value) in &task.matrix {
            env_hashed.push(EnvHashed {
                name: matrix_variable(axis),
                value: Some(Sum::of(value.as_bytes())),
            });
        }
        let components = Components {
            platform: self.platform.id().to_owned(),
            project: task.project.clone(),
            task: task.name.clone(),
            matrix: task
                .matrix
                .iter()
                .map(|(axis, value)| (axis.clone(), value.clone()))
                .collect(),
            command,
            cwd: task.cwd.clone(),
            toolchain: self.toolchain,
            env_hashed,
            env_pass_names: passed_names(&scopes, self.system),
            env_files,
            inputs,
            input_symlinks,
            dep_keys,
            dep_projects,
            manifests,
            lockfiles,
            global,
            outputs_decl: task.outputs.clone(),
            options: Options {
                network: task.network.as_ref().map(|network| {
                    match network {
                        Network::None => "none",
                        Network::Any => "any",
                    }
                    .to_owned()
                }),
                protected: task.protected.clone(),
            },
            engine: task.engine.as_ref().and_then(engine_key),
        };
        Gathered {
            components: Some(components),
            no_key: None,
            warnings,
        }
    }

    /// The paths the inputs of `task` select, sorted, with a warning for each glob that
    /// matched no file; or why the task has no key.
    fn select(&self, task: &Task, warnings: &mut Vec<Warning>) -> Result<Vec<String>, NoKey> {
        let mut globs: Vec<(&str, String)> = Vec::new();
        let mut excluded: Vec<String> = Vec::new();
        for entry in &task.inputs {
            match input_pattern(&task.project, entry) {
                InputPattern::Glob(glob) => globs.push((entry, glob)),
                InputPattern::Exclusion(Some(glob)) => excluded.push(glob),
                InputPattern::Exclusion(None) | InputPattern::Unsupported => {
                    return Err(no_key(
                        codes::NO_INPUTS,
                        "unsupported-input",
                        format!(
                            "the input \"{entry}\" of {} cannot be read by the matcher, so the files it selects are not known",
                            task.id
                        ),
                    ));
                }
            }
        }
        if globs.is_empty() {
            return Err(no_key(
                codes::NO_INPUTS,
                "no-inputs",
                format!("{} has no \"inputs\" that select a file", task.id),
            ));
        }
        let files = self.tree.files();
        let mut chosen: BTreeSet<&str> = BTreeSet::new();
        for (entry, glob) in &globs {
            let prefix = literal_prefix(glob);
            // The files a glob names under a submodule are not listed, so they cannot be read:
            // any submodule below the start of a glob, that no `!` entry excludes, is reached.
            let wildcard = prefix != *glob;
            let reached = self
                .tree
                .submodules_reached(&prefix, wildcard)
                .into_iter()
                .find(|path| !excluded.iter().any(|ex| excludes_all_of(ex, path)));
            if let Some(path) = reached {
                return Err(submodule(&path));
            }
            let start = files.partition_point(|path| path.as_str() < prefix.as_str());
            let mut matched = false;
            for path in files.iter().skip(start) {
                if !path.starts_with(prefix.as_str()) {
                    break;
                }
                if input_reaches(glob, path) {
                    matched = true;
                    chosen.insert(path);
                }
            }
            if !matched {
                warnings.push(Warning {
                    code: codes::GLOB_MATCHED_NOTHING.to_owned(),
                    message: format!("input \"{entry}\" of {} matched no file", task.id),
                    entry: (*entry).to_owned(),
                });
            }
        }
        #[cfg(test)]
        if fault::is(fault::Fault::IgnoreExclusions) {
            excluded.clear();
        }
        Ok(chosen
            .into_iter()
            .filter(|path| !excluded.iter().any(|glob| input_reaches(glob, path)))
            .map(str::to_owned)
            .collect())
    }

    /// The files and links the selected paths are now.
    fn read_inputs(&self, selected: &[String]) -> Result<(Vec<InputFile>, Vec<Link>), NoKey> {
        let mut inputs = Vec::new();
        let mut links = Vec::new();
        for path in selected {
            match self.tree.stat(path) {
                Stat::Missing => {}
                Stat::File { executable, digest } => {
                    #[cfg(test)]
                    let executable = executable && !fault::is(fault::Fault::DropExecutableBit);
                    inputs.push(InputFile {
                        path: path.clone(),
                        executable,
                        digest,
                    });
                }
                Stat::Link { target } => {
                    if leaves(path, &target) {
                        return Err(no_key(
                            codes::UNREADABLE,
                            "link-leaves",
                            format!(
                                "the selected link {path} points to {target}, which is outside the repository"
                            ),
                        ));
                    }
                    links.push(Link {
                        path: path.clone(),
                        target,
                    });
                }
                Stat::Submodule => return Err(submodule(path)),
                Stat::Other => return Err(unreadable(path, "it is not a regular file")),
                Stat::Unreadable(why) => return Err(unreadable(path, &why)),
            }
        }
        Ok((inputs, links))
    }

    /// The environment files in the order they are applied: `[env]`'s, then the task's.
    fn env_files(&self, task: &Task) -> Result<Vec<Named>, NoKey> {
        let mut out = Vec::new();
        for scope in [self.contract.env.as_ref(), task.env.as_ref()]
            .into_iter()
            .flatten()
        {
            for file in &scope.files {
                let failed = |why: &str| {
                    no_key(
                        codes::DEFINITION_UNREADABLE,
                        "environment-file",
                        format!("the environment file {file} cannot be read: {why}"),
                    )
                };
                let path = env_file_path(file)
                    .ok_or_else(|| failed("it is not a relative path inside the repository"))?;
                let path = path.to_string_lossy().replace('\\', "/");
                let path = path.strip_prefix("./").unwrap_or(&path).to_owned();
                match self.tree.stat(&path) {
                    Stat::File { digest, .. } => out.push(Named { name: path, digest }),
                    Stat::Missing => return Err(failed("it does not exist")),
                    Stat::Other | Stat::Link { .. } | Stat::Submodule => {
                        return Err(failed("it is not a regular file"));
                    }
                    Stat::Unreadable(why) => return Err(failed(&why)),
                }
            }
        }
        Ok(out)
    }

    /// `dep_projects`, `manifests`, `lockfiles` and `global`.
    fn project_files(&self, task: &Task) -> Result<ProjectFiles, NoKey> {
        let project = self.layout.projects.get(task.project.as_str()).copied();
        let mut dep_projects = Vec::new();
        if let Some(project) = project {
            for reached in reached_projects(&self.layout.dependencies, project.id.as_str()) {
                let digest = self.file_list(reached).map_err(|why| {
                    no_key(
                        codes::UNREADABLE,
                        "unreadable",
                        format!("a file of the project {reached}, which {} depends on, cannot be read: {why}", task.id),
                    )
                })?;
                dep_projects.push(Named {
                    name: reached.to_owned(),
                    digest,
                });
            }
        }
        let mut manifests = Vec::new();
        let mut lockfiles = Vec::new();
        if let Some(project) = project {
            let mut paths: BTreeSet<&str> = BTreeSet::new();
            let mut locks: BTreeSet<&str> = BTreeSet::new();
            for manifest in &project.manifests {
                paths.insert(manifest.path.as_str());
                for name in lockfile_names(&manifest.ecosystem) {
                    locks.extend(
                        self.layout
                            .lockfiles
                            .get(name)
                            .into_iter()
                            .flatten()
                            .map(String::as_str),
                    );
                }
            }
            for path in paths {
                manifests.extend(self.named(path)?);
            }
            for path in locks {
                lockfiles.extend(self.named(path)?);
            }
        }
        let mut global = Vec::new();
        for path in &self.layout.global {
            global.extend(self.named(path)?);
        }
        Ok(ProjectFiles {
            dep_projects,
            manifests,
            lockfiles,
            global,
        })
    }

    /// A file of the repository and its digest; `None` when it is listed and gone.
    fn named(&self, path: &str) -> Result<Option<Named>, NoKey> {
        match self.tree.stat(path) {
            Stat::Missing => Ok(None),
            Stat::File { digest, .. } => Ok(Some(Named {
                name: path.to_owned(),
                digest,
            })),
            Stat::Other | Stat::Link { .. } | Stat::Submodule => {
                Err(unreadable(path, "it is not a regular file"))
            }
            Stat::Unreadable(why) => Err(unreadable(path, &why)),
        }
    }

    /// The digest of the list of the files a project owns, once per project.
    fn file_list(&self, project: &str) -> Result<Sum, String> {
        if let Some(known) = self.lists.borrow().get(project) {
            return known.clone();
        }
        let mut entries = Vec::new();
        let mut failed = None;
        for path in self.layout.owned.get(project).into_iter().flatten() {
            match self.tree.stat(path) {
                Stat::Missing => {}
                Stat::File { executable, digest } => entries.push(FileEntry::File(InputFile {
                    path: path.clone(),
                    executable,
                    digest,
                })),
                Stat::Link { target } => entries.push(FileEntry::Link(Link {
                    path: path.clone(),
                    target,
                })),
                Stat::Submodule => {
                    failed = Some(format!("{path}: a submodule"));
                    break;
                }
                Stat::Other => {
                    failed = Some(format!("{path}: it is not a regular file"));
                    break;
                }
                Stat::Unreadable(why) => {
                    failed = Some(format!("{path}: {why}"));
                    break;
                }
            }
        }
        let result = failed.map_or_else(|| Ok(file_list_digest(&entries)), Err);
        self.lists
            .borrow_mut()
            .insert(project.to_owned(), result.clone());
        result
    }
}

/// Whether the exclusion `ex` leaves nothing under the submodule `path` for sure: it matches the
/// path itself (or a directory above it), or it is such a glob followed by `/**` or `/**/*`.
/// Nothing else counts: an exclusion of some names under the submodule leaves the others.
fn excludes_all_of(ex: &str, path: &str) -> bool {
    let ex = ex.strip_suffix('/').unwrap_or(ex);
    input_reaches(ex, path)
        || ["/**/*", "/**"]
            .iter()
            .filter_map(|tail| ex.strip_suffix(tail))
            .any(|head| input_reaches(head, path))
}

fn submodule(path: &str) -> NoKey {
    no_key(
        codes::UNREADABLE,
        "unreadable",
        format!(
            "a submodule is selected: {path}; schema 1 does not read the commit of a submodule"
        ),
    )
}

fn unreadable(path: &str, why: &str) -> NoKey {
    no_key(
        codes::UNREADABLE,
        "unreadable",
        format!("{path} cannot be read: {why}"),
    )
}

/// The command as the key has it, or why it cannot be read.
fn command(task: &Task, platform: Platform) -> Result<Command, NoKey> {
    match &task.command {
        codebase_plan::Command::Run(text) => {
            let segments = parse_run(text).map_err(|error| {
                no_key(
                    codes::DEFINITION_UNREADABLE,
                    "command",
                    format!(
                        "the run of {} cannot be split into words: {}",
                        task.id, error.what
                    ),
                )
            })?;
            Ok(Command::Run {
                segments: segments
                    .into_iter()
                    .map(|segment| Segment {
                        env: segment.env,
                        argv: segment.argv,
                    })
                    .collect(),
            })
        }
        codebase_plan::Command::Script(text) => Ok(Command::Script {
            shell: if platform.os() == "windows" {
                "cmd"
            } else {
                "sh"
            }
            .to_owned(),
            text: text.clone(),
        }),
    }
}

/// The directory part of `glob` that holds no wildcard, ending in `/` when it is not the whole
/// glob: every path the glob reaches starts with it.
fn literal_prefix(glob: &str) -> String {
    let mut prefix = String::new();
    let mut parts = glob.split('/').peekable();
    while let Some(part) = parts.next() {
        if part.contains(['*', '?']) {
            return prefix;
        }
        prefix.push_str(part);
        if parts.peek().is_some() {
            prefix.push('/');
        }
    }
    prefix
}

/// Whether the link `path` with `target` points outside the repository, by the text alone.
fn leaves(path: &str, target: &str) -> bool {
    let rooted = target.starts_with(['/', '\\']) || target.as_bytes().get(1) == Some(&b':');
    if rooted {
        return true;
    }
    let mut depth = path.matches('/').count();
    for part in target.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            _ => depth += 1,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_literal_prefix_stops_at_the_first_wildcard() {
        assert_eq!(literal_prefix("app/src/**"), "app/src/");
        assert_eq!(literal_prefix("app/sr*"), "app/");
        assert_eq!(literal_prefix("**/x"), "");
        assert_eq!(literal_prefix("app/main.ts"), "app/main.ts");
    }

    #[test]
    fn a_link_leaves_when_its_target_climbs_above_the_root() {
        assert!(leaves("a/b.ts", "../../x"));
        assert!(!leaves("a/b.ts", "../x"));
        assert!(!leaves("a/b.ts", "c.ts"));
        assert!(!leaves("a/b/c.ts", "../../d"));
        assert!(leaves("a/b/c.ts", "../../../d"));
        assert!(leaves("a/b.ts", "/etc/passwd"));
        assert!(leaves("a/b.ts", "C:\\x"));
        assert!(!leaves("a.ts", "b/../c"));
    }
}

/// The `engine` component of the key of a task an engine made: the digests are the ones the
/// plan holds, 64 hex digits each.
fn engine_key(info: &codebase_plan::EngineInfo) -> Option<codebase_cache::key::EngineKey> {
    Some(codebase_cache::key::EngineKey {
        capability: info.capability.clone(),
        engine: info.engine.clone(),
        mode: info.mode.clone(),
        file: Sum::from_hex(&info.file_digest)?,
        settings: Sum::from_hex(&info.settings_digest)?,
        config: match &info.config {
            Some(config) => Some(Sum::from_hex(&config.digest)?),
            None => None,
        },
    })
}
