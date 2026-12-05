//! The resolved task of every project (design/06 section 2): a `[tasks.<name>]` with `for`
//! is instantiated for every project its selector matches; a `[project."x".tasks.<name>]`
//! overrides that task field by field, or defines a task of its own for a project the
//! selector did not match. Each field keeps where it was written.

use std::collections::{BTreeMap, HashMap};

use codebase_model::contract::{
    Contract, Env, Network, ReadyWhen, Resources, StagedVariant, Task as Declared,
};
use codebase_model::{Project, glob_matches};
use codebase_rules::Selector;

use crate::Repository;
use crate::codes;
use crate::sources::{REPLACE, Scope, Sources};
use crate::types::{Command, EngineTask, Error, Origin, Task};

/// A task resolved but for its `needs`, which are still as written.
pub(crate) struct Draft {
    pub(crate) task: Task,
    pub(crate) needs: Vec<String>,
    /// The table the `needs` entries are written in.
    pub(crate) needs_scope: Scope,
}

/// Every task of every project, keyed by project then name, and the problems found.
pub(crate) struct Resolved<'a> {
    pub(crate) drafts: BTreeMap<(String, String), Draft>,
    pub(crate) errors: Vec<Error>,
    pub(crate) sources: Sources<'a>,
}

/// The fields of a task while it is being resolved, with their provenance.
struct Fields {
    run: Option<String>,
    script: Option<String>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    reports: Vec<String>,
    needs: Vec<String>,
    env: Option<Env>,
    timeout: Option<String>,
    retries: Option<u32>,
    network: Option<Network>,
    protected: Vec<String>,
    resources: Option<Resources>,
    persistent: Option<bool>,
    ready_when: Option<ReadyWhen>,
    interactive: Option<bool>,
    cache: Option<bool>,
    staged: Option<StagedVariant>,
    defined: Vec<Origin>,
    provenance: BTreeMap<String, Vec<Origin>>,
    needs_scope: Scope,
}

/// The fields whose value is one value: the last text that states it sets it.
const SCALARS: [&str; 9] = [
    "run",
    "script",
    "timeout",
    "retries",
    "network",
    "persistent",
    "ready_when",
    "interactive",
    "cache",
];

/// The lists and tables: every text that states them adds to them (design/02 section 6).
const COMPOUNDS: [&str; 7] = [
    "inputs",
    "outputs",
    "reports",
    "needs",
    "protected",
    "env",
    "resources",
];

/// The inputs of an override without its leading `"!replace"`.
fn without_marker(inputs: &[String]) -> Vec<String> {
    match inputs.split_first() {
        Some((first, rest)) if first == REPLACE => rest.to_vec(),
        Some(_) | None => inputs.to_vec(),
    }
}

impl Fields {
    /// The task of one table, as it is written there. `strip` drops the marker of `inputs`,
    /// for an override that stands alone.
    ///
    /// When a layer and the repository both write an override table, one with `run` and the
    /// other with `script`, the merge keeps both: in an override, the text merged last sets
    /// the command, as it sets any scalar, and clears the other (the repository is merged
    /// last). In `[tasks.<name>]` both are kept, and refused with CBK-0523.
    fn of(task: &Declared, scope: &Scope, sources: &Sources<'_>, strip: bool) -> Self {
        let mut fields = Self::as_written(task, scope, sources, strip);
        if let (Scope::Project(..), Some(_), Some(_)) = (scope, &fields.run, &fields.script) {
            let last = |field| sources.stated(scope, Some(field)).pop().map(|(i, _)| i);
            match (last("run"), last("script")) {
                (Some(run), Some(script)) if run > script => {
                    fields.script = None;
                    fields.provenance.remove("script");
                }
                (Some(run), Some(script)) if script > run => {
                    fields.run = None;
                    fields.provenance.remove("run");
                }
                // The same text sets both: the contract refuses it already (CBK-0114).
                (Some(_) | None, Some(_) | None) => {}
            }
        }
        fields
    }

    fn as_written(task: &Declared, scope: &Scope, sources: &Sources<'_>, strip: bool) -> Self {
        let mut provenance = BTreeMap::new();
        for field in SCALARS {
            let mut origins = sources.origins(scope, Some(field));
            if let Some(last) = origins.pop() {
                provenance.insert(field.to_owned(), vec![last]);
            }
        }
        for field in COMPOUNDS {
            let origins = sources.origins(scope, Some(field));
            if !origins.is_empty() {
                provenance.insert(field.to_owned(), origins);
            }
        }
        Self {
            run: task.run.clone(),
            script: task.script.clone(),
            inputs: if strip {
                without_marker(&task.inputs)
            } else {
                task.inputs.clone()
            },
            outputs: task.outputs.clone(),
            reports: task.reports.clone(),
            needs: task.needs.clone(),
            env: task.env.clone(),
            timeout: task.timeout.clone(),
            retries: task.retries,
            network: task.network,
            protected: task.protected.clone(),
            resources: task.resources.clone(),
            persistent: task.persistent,
            ready_when: task.ready_when.clone(),
            interactive: task.interactive,
            cache: task.cache,
            staged: task.staged.clone(),
            defined: sources.origins(scope, None),
            provenance,
            needs_scope: scope.clone(),
        }
    }

    /// Takes the provenance of `field` from `over`, which sets the field.
    fn take(&mut self, over: &Self, field: &str) {
        match over.provenance.get(field) {
            Some(origins) => {
                self.provenance.insert(field.to_owned(), origins.clone());
            }
            None => {
                self.provenance.remove(field);
            }
        }
    }

    /// Whether `over` states the list or table `field`: a text says so, or it is not empty.
    fn states(over: &Self, field: &str, non_empty: bool) -> bool {
        over.provenance.contains_key(field) || non_empty
    }

    /// `[project."x".tasks.<name>]` over the inherited task: the scalars are replaced, `run`
    /// clears `script` and the reverse, `inputs` is added to unless it starts with
    /// `"!replace"`, the other lists (`reports` among them, as `outputs`) and the tables are
    /// replaced whole.
    fn apply(&mut self, over: Self, replaces_inputs: bool) {
        // An override that still has both (one text sets both) keeps both: CBK-0523.
        if over.run.is_some() || over.script.is_some() {
            self.run.clone_from(&over.run);
            self.script.clone_from(&over.script);
            self.take(&over, "run");
            self.take(&over, "script");
        }
        if over.timeout.is_some() {
            self.timeout.clone_from(&over.timeout);
            self.take(&over, "timeout");
        }
        if over.retries.is_some() {
            self.retries = over.retries;
            self.take(&over, "retries");
        }
        if over.network.is_some() {
            self.network = over.network;
            self.take(&over, "network");
        }
        if over.persistent.is_some() {
            self.persistent = over.persistent;
            self.take(&over, "persistent");
        }
        if over.ready_when.is_some() {
            self.ready_when.clone_from(&over.ready_when);
            self.take(&over, "ready_when");
        }
        if over.interactive.is_some() {
            self.interactive = over.interactive;
            self.take(&over, "interactive");
        }
        if over.cache.is_some() {
            self.cache = over.cache;
            self.take(&over, "cache");
        }
        if over.staged.is_some() {
            self.staged.clone_from(&over.staged);
        }
        if Self::states(&over, "inputs", !over.inputs.is_empty()) {
            let marked = replaces_inputs || over.inputs.first().is_some_and(|i| i == REPLACE);
            let added = without_marker(&over.inputs);
            let origins = over.provenance.get("inputs").cloned().unwrap_or_default();
            if marked {
                self.inputs = added;
                self.provenance.insert("inputs".to_owned(), origins);
            } else {
                self.inputs.extend(added);
                self.provenance
                    .entry("inputs".to_owned())
                    .or_default()
                    .extend(origins);
            }
            if self.provenance.get("inputs").is_some_and(Vec::is_empty) {
                self.provenance.remove("inputs");
            }
        }
        if Self::states(&over, "outputs", !over.outputs.is_empty()) {
            self.outputs.clone_from(&over.outputs);
            self.take(&over, "outputs");
        }
        if Self::states(&over, "reports", !over.reports.is_empty()) {
            self.reports.clone_from(&over.reports);
            self.take(&over, "reports");
        }
        if Self::states(&over, "needs", !over.needs.is_empty()) {
            self.needs.clone_from(&over.needs);
            self.needs_scope = over.needs_scope.clone();
            self.take(&over, "needs");
        }
        if Self::states(&over, "protected", !over.protected.is_empty()) {
            self.protected.clone_from(&over.protected);
            self.take(&over, "protected");
        }
        if over.env.is_some() {
            self.env.clone_from(&over.env);
            self.take(&over, "env");
        }
        if over.resources.is_some() {
            self.resources.clone_from(&over.resources);
            self.take(&over, "resources");
        }
        self.defined.extend(over.defined);
    }

    fn into_draft(self, project: &str, name: &str, errors: &mut Vec<Error>) -> Draft {
        let id = format!("{project}#{name}");
        let at = self.defined.last().cloned();
        let command = match (self.run, self.script) {
            (Some(run), None) => Command::Run(run),
            (None, Some(script)) => Command::Script(script),
            (None, None) => {
                errors.push(Error::new(
                    codes::COMMAND,
                    format!("task `{id}` has neither `run` nor `script`"),
                    "a task runs a command: a command line in `run` or a shell script in `script`",
                    format!(
                        "add `run = \"...\"` to `[tasks.{name}]` or to `[project.\"{project}\".tasks.{name}]`"
                    ),
                    at,
                ));
                Command::Run(String::new())
            }
            (Some(run), Some(_)) => {
                errors.push(Error::new(
                    codes::COMMAND,
                    format!("task `{id}` has both `run` and `script` once its layers are merged"),
                    "`run` and `script` are alternatives: in `[tasks.<name>]`, a layer and the repository set one each",
                    format!(
                        "set the one you want in `[project.\"{project}\".tasks.{name}]`, where the text merged last sets the command and clears the other"
                    ),
                    at,
                ));
                Command::Run(run)
            }
        };
        Draft {
            task: Task {
                id,
                project: project.to_owned(),
                name: name.to_owned(),
                command,
                cwd: project.to_owned(),
                inputs: self.inputs,
                outputs: self.outputs,
                reports: self.reports,
                needs: Vec::new(),
                env: self.env,
                timeout: self.timeout,
                retries: self.retries,
                network: self.network,
                protected: self.protected,
                resources: self.resources,
                persistent: self.persistent,
                ready_when: self.ready_when,
                interactive: self.interactive,
                cache: self.cache,
                staged: self.staged,
                defined: self.defined,
                provenance: self.provenance,
                matrix: BTreeMap::new(),
                workflow_steps: Vec::new(),
                affected_by: Vec::new(),
                engine: None,
            },
            needs: self.needs,
            needs_scope: self.needs_scope,
        }
    }
}

/// The projects a `[project."<key>"]` table applies to: by glob of ids, or by alias, as the
/// model applies its tags.
fn overridden<'p>(
    key: &str,
    projects: &'p [Project],
    by_name: &HashMap<&str, &'p Project>,
) -> Vec<&'p Project> {
    // A key without a glob character names one project: found without a scan. A key the
    // index does not hold (`./packages/a`, a glob) is matched against every project.
    if !key.contains(['*', '?', '[', '{'])
        && let Some(project) = by_name.get(key)
    {
        return vec![*project];
    }
    projects
        .iter()
        .filter(|p| glob_matches(key, &p.id) || p.aliases.iter().any(|a| a == key))
        .collect()
}

fn inherited(
    contract: &Contract,
    projects: &[Project],
    sources: &Sources<'_>,
    errors: &mut Vec<Error>,
) -> BTreeMap<(String, String), Fields> {
    let mut out = BTreeMap::new();
    for (name, task) in &contract.tasks {
        let Some(text) = &task.r#for else {
            continue;
        };
        let scope = Scope::Inherited(name.clone());
        let selector = match Selector::parse(text) {
            Ok(selector) => selector,
            Err(error) => {
                errors.push(Error::new(
                    codes::INVALID_REFERENCE,
                    format!("`for = \"{text}\"` of `[tasks.{name}]` is not a selector: {error}"),
                    "`for` selects the projects that inherit the task: `kind:`, `lang:`, `tag:`, `path:`, combined with `&`, `|`, `!`",
                    "write a selector such as `kind:package & lang:typescript`",
                    sources.origins(&scope, Some("for")).pop(),
                ));
                continue;
            }
        };
        for project in projects.iter().filter(|p| selector.matches(p)) {
            out.insert(
                (project.id.clone(), name.clone()),
                Fields::of(task, &scope, sources, false),
            );
        }
    }
    out
}

/// The overrides of every task of every project, and the tables that apply to none.
fn overrides<'c>(
    contract: &'c Contract,
    projects: &[Project],
    sources: &Sources<'_>,
    errors: &mut Vec<Error>,
) -> BTreeMap<(String, String), Vec<(Scope, &'c Declared)>> {
    let mut out: BTreeMap<(String, String), Vec<(Scope, &Declared)>> = BTreeMap::new();
    let mut by_name: HashMap<&str, &Project> = HashMap::new();
    for project in projects {
        for alias in &project.aliases {
            by_name.entry(alias.as_str()).or_insert(project);
        }
    }
    for project in projects {
        by_name.insert(project.id.as_str(), project);
    }
    for (key, over) in &contract.project {
        for (name, task) in &over.tasks {
            let scope = Scope::Project(key.clone(), name.clone());
            if task.r#for.is_some() {
                errors.push(Error::new(
                    codes::FOR_IN_PROJECT,
                    format!("`[project.\"{key}\".tasks.{name}]` has a `for`"),
                    "a task of `[project.\"x\"]` belongs to the projects its key names; `for` belongs to `[tasks.<name>]`",
                    format!("remove `for` here, or move the task to `[tasks.{name}]` with its `for`"),
                    sources.origins(&scope, Some("for")).pop(),
                ));
            }
            let matched = overridden(key, projects, &by_name);
            if matched.is_empty() {
                errors.push(Error::new(
                    codes::ORPHAN_OVERRIDE,
                    format!("`[project.\"{key}\".tasks.{name}]` names no project"),
                    "the key of `[project.\"x\"]` is a project path, a glob of paths or an alias",
                    "correct the key (`codebase workspace` lists the projects), or remove the table",
                    sources.origins(&scope, None).pop(),
                ));
                continue;
            }
            for project in matched {
                out.entry((project.id.clone(), name.clone()))
                    .or_default()
                    .push((scope.clone(), task));
            }
        }
    }
    out
}

pub(crate) fn tasks<'a>(repository: &Repository<'a>) -> Resolved<'a> {
    let sources = Sources::new(repository.sources);
    let contract = repository.contract;
    let projects = repository.workspace.projects.as_slice();
    let mut errors = Vec::new();
    let mut fields = inherited(contract, projects, &sources, &mut errors);

    for ((project, name), applied) in overrides(contract, projects, &sources, &mut errors) {
        let [(scope, task)] = applied.as_slice() else {
            let keys: Vec<String> = applied
                .iter()
                .filter_map(|(scope, _)| match scope {
                    Scope::Project(key, _) => Some(format!("`[project.\"{key}\".tasks.{name}]`")),
                    Scope::Inherited(_) => None,
                })
                .collect();
            let at = applied
                .last()
                .and_then(|(scope, _)| sources.origins(scope, None).pop());
            errors.push(Error::new(
                codes::OVERLAPPING_OVERRIDES,
                format!(
                    "task `{project}#{name}` is overridden by {}",
                    keys.join(" and ")
                ),
                "an override applies field by field to one task; with two, which one wins is not said",
                "keep one table for this project: narrow the glob or the alias of the other key",
                at,
            ));
            continue;
        };
        let replaces = sources.replaces_inputs(scope);
        let key = (project, name);
        match fields.remove(&key) {
            Some(mut base) => {
                base.apply(Fields::of(task, scope, &sources, false), replaces);
                fields.insert(key, base);
            }
            None => {
                fields.insert(key, Fields::of(task, scope, &sources, true));
            }
        }
    }

    let mut drafts: BTreeMap<(String, String), Draft> = fields
        .into_iter()
        .map(|((project, name), f)| {
            let draft = f.into_draft(&project, &name, &mut errors);
            ((project, name), draft)
        })
        .collect();
    // The tasks of the engines (MIS-0098): a task of the contract with the same name for the
    // project replaces it, and says nothing.
    for spec in repository.engines {
        let key = (spec.project.clone(), spec.capability.clone());
        if drafts.contains_key(&key) {
            continue;
        }
        match &spec.outcome {
            Ok(task) => {
                drafts.insert(key, engine_draft(&spec.project, &spec.capability, task));
            }
            Err(error) => errors.push(error.clone()),
        }
    }
    Resolved {
        drafts,
        errors,
        sources,
    }
}

/// The draft of a task an engine makes: the command of its `check` table, the `selects` as
/// inputs, and the engine file as where it was defined.
fn engine_draft(project: &str, name: &str, task: &EngineTask) -> Draft {
    let mut provenance = BTreeMap::new();
    provenance.insert("run".to_owned(), vec![task.origin.clone()]);
    if !task.inputs.is_empty() {
        provenance.insert("inputs".to_owned(), vec![task.origin.clone()]);
    }
    let env = (!task.pass.is_empty()).then(|| Env {
        pass: task.pass.clone(),
        ..Env::default()
    });
    if env.is_some() {
        provenance.insert("env".to_owned(), vec![task.origin.clone()]);
    }
    Draft {
        task: Task {
            id: format!("{project}#{name}"),
            project: project.to_owned(),
            name: name.to_owned(),
            command: Command::Run(task.run.clone()),
            cwd: project.to_owned(),
            inputs: task.inputs.clone(),
            outputs: Vec::new(),
            reports: Vec::new(),
            needs: Vec::new(),
            env,
            timeout: None,
            retries: None,
            network: None,
            protected: Vec::new(),
            resources: None,
            persistent: None,
            ready_when: None,
            interactive: None,
            cache: None,
            defined: vec![task.origin.clone()],
            provenance,
            matrix: BTreeMap::new(),
            workflow_steps: Vec::new(),
            affected_by: Vec::new(),
            engine: Some(task.info.clone()),
            staged: None,
        },
        needs: Vec::new(),
        needs_scope: Scope::Inherited(name.to_owned()),
    }
}
