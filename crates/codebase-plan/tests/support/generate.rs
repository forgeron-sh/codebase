//! Generated repositories for the property of `--affected` (MIS-0039 J3), from a seed: a base
//! state and a head state made from it by random edits, both as maps of a path to its bytes.
//!
//! A repository has npm projects `p/<k>` (a root `package.json` with workspaces, a manifest
//! each, `workspace:*` dependencies on lower projects), Cargo projects `c/<k>`, `depends_on`
//! edges from npm to Cargo projects, tasks `t<i>` with `for` selectors, inputs of every
//! supported and unsupported form, `needs` of the four forms (only to tasks of a lower number,
//! or `^` to the same name, so that no cycle is made), overrides, `[env]` with its files,
//! lockfiles, `tools/` and `codebase.lock`. The generator is a small seeded one written here
//! (no third-party crate): the same seed gives the same repositories on every system.
//!
//! Shared by `crates/codebase-plan/tests/affected_property.rs` and
//! `crates/codebase/tests/affected_cli.rs`; not every user uses all of it.
#![allow(dead_code)]

use std::collections::BTreeMap;

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, parse};
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Repository, Source};

pub type Files = BTreeMap<String, Vec<u8>>;

/// SplitMix64: small, seeded, the same everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x5eed_0039_a11e_c7ed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (0 when `n` is 0).
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        usize::try_from(self.next() % u64::try_from(n).unwrap_or(1)).unwrap_or(0)
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let index = self.below(items.len());
        items.get(index)
    }
}

/// The inputs a task may have: supported, unsupported and exclusions.
const INPUTS: [&str; 17] = [
    "src/**",
    "src/*.ts",
    "src/?.ts",
    "test/**",
    "docs",
    "gen/**",
    "**",
    "!gen/**",
    "!src/b.ts",
    "*.md",
    "/shared/**",
    "/shared/a.json",
    "../0/src/**",
    "^:outputs",
    "@file:sources",
    "src/{a,b}.ts",
    "src/[ab].ts",
];

/// The files of a project, relative to its directory.
const PROJECT_FILES: [&str; 8] = [
    "src/a.ts",
    "src/b.ts",
    "src/ab.ts",
    "src/deep/c.ts",
    "test/t.ts",
    "docs/d.md",
    "gen/g.ts",
    "README.md",
];

/// The files at the root, or anywhere: shared data, environment files, tools, locks.
const ROOT_FILES: [&str; 10] = [
    "shared/a.json",
    "shared/b.json",
    "ci.env",
    "x.env",
    "tools/node.toml",
    "tools/rust.toml",
    "codebase.lock",
    "package-lock.json",
    "Cargo.lock",
    "notes/readme.md",
];

/// The selectors of `for`.
const SELECTORS: [&str; 7] = [
    "*",
    "*",
    "kind:lib",
    "kind:crate",
    "lang:javascript",
    "lang:rust",
    "path:p/0",
];

#[derive(Clone, Debug)]
struct TaskSpec {
    name: String,
    selector: Option<String>,
    run: String,
    inputs: Vec<String>,
    needs: Vec<String>,
    env_files: Vec<String>,
}

#[derive(Clone, Debug)]
struct OverrideSpec {
    project: String,
    task: String,
    run: Option<String>,
    inputs: Option<Vec<String>>,
    needs: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
struct Spec {
    /// The `workspace:*` dependencies of each npm project, on lower ones.
    npm: Vec<Vec<usize>>,
    versions: Vec<u32>,
    crates: usize,
    /// `depends_on` from an npm project to a Cargo project.
    depends_on: Vec<(usize, usize)>,
    tasks: Vec<TaskSpec>,
    overrides: Vec<OverrideSpec>,
    env_pass: Vec<String>,
    env_files: Vec<String>,
    /// Every other file.
    files: Files,
    next_task: usize,
}

fn project_dirs(spec: &Spec) -> Vec<String> {
    let mut out: Vec<String> = (0..spec.npm.len()).map(|k| format!("p/{k}")).collect();
    out.extend((0..spec.crates).map(|k| format!("c/{k}")));
    out
}

fn inputs(rng: &mut Rng) -> Vec<String> {
    if rng.chance(15) {
        return Vec::new();
    }
    let count = 1 + rng.below(3);
    (0..count)
        .filter_map(|_| rng.pick(&INPUTS).map(|s| (*s).to_owned()))
        .collect()
}

/// A `needs` entry of the task numbered `number` towards the task numbered `to` (`to` below
/// `number`, or `to == number` for `^`).
fn need(rng: &mut Rng, spec: &Spec, number: usize) -> Option<String> {
    let lower: Vec<&TaskSpec> = spec
        .tasks
        .iter()
        .filter(|t| task_number(&t.name) < number)
        .collect();
    let form = rng.below(4);
    if form == 3 || lower.is_empty() {
        return Some(format!("^t{number}"));
    }
    let target = rng.pick(&lower)?;
    let dirs = project_dirs(spec);
    Some(match form {
        0 => target.name.clone(),
        1 => format!("^{}", target.name),
        _ if rng.chance(50) => format!("*#{}", target.name),
        _ => format!("{}#{}", rng.pick(&dirs)?, target.name),
    })
}

fn task_number(name: &str) -> usize {
    name.trim_start_matches('t').parse().unwrap_or(0)
}

fn new_task(rng: &mut Rng, spec: &Spec) -> TaskSpec {
    let number = spec.next_task;
    let mut needs = Vec::new();
    for _ in 0..rng.below(3) {
        if let Some(entry) = need(rng, spec, number)
            && !needs.contains(&entry)
        {
            needs.push(entry);
        }
    }
    let env_files = if rng.chance(15) {
        vec!["x.env".to_owned()]
    } else {
        Vec::new()
    };
    TaskSpec {
        name: format!("t{number}"),
        selector: if rng.chance(90) {
            rng.pick(&SELECTORS).map(|s| (*s).to_owned())
        } else {
            None
        },
        run: format!("run{}", rng.below(3)),
        inputs: inputs(rng),
        needs,
        env_files,
    }
}

fn new_override(rng: &mut Rng, spec: &Spec) -> Option<OverrideSpec> {
    let project = rng.pick(&project_dirs(spec))?.clone();
    let task = rng.pick(&spec.tasks)?.name.clone();
    if spec
        .overrides
        .iter()
        .any(|o| o.project == project && o.task == task)
    {
        return None;
    }
    Some(OverrideSpec {
        project,
        task: task.clone(),
        run: Some(format!("over{}", rng.below(3))),
        inputs: if rng.chance(40) {
            Some(inputs(rng))
        } else {
            None
        },
        needs: if rng.chance(30) {
            let number = task_number(&task);
            Some(need(rng, spec, number).into_iter().collect())
        } else {
            None
        },
    })
}

/// The bytes of a new file: `codebase.lock` stays a lock `codebase plan` reads.
fn content(path: &str, tag: &str) -> Vec<u8> {
    if path == "codebase.lock" {
        format!("version = 1\n# {tag}\n").into_bytes()
    } else {
        format!("# {tag}\n").into_bytes()
    }
}

fn random_path(rng: &mut Rng, spec: &Spec) -> Option<String> {
    if rng.chance(70) {
        let dir = rng.pick(&project_dirs(spec))?.clone();
        let file = rng.pick(&PROJECT_FILES)?;
        Some(format!("{dir}/{file}"))
    } else {
        rng.pick(&ROOT_FILES).map(|s| (*s).to_owned())
    }
}

fn spec(rng: &mut Rng) -> Spec {
    let npm_count = 1 + rng.below(4);
    let npm: Vec<Vec<usize>> = (0..npm_count)
        .map(|k| (0..k).filter(|_| rng.chance(35)).collect())
        .collect();
    let crates = rng.below(3);
    let mut depends_on = Vec::new();
    for k in 0..npm_count {
        if crates > 0 && rng.chance(30) {
            depends_on.push((k, rng.below(crates)));
        }
    }
    let mut spec = Spec {
        versions: vec![1; npm_count],
        npm,
        crates,
        depends_on,
        tasks: Vec::new(),
        overrides: Vec::new(),
        env_pass: if rng.chance(50) {
            vec!["CI".to_owned()]
        } else {
            Vec::new()
        },
        env_files: if rng.chance(50) {
            vec!["ci.env".to_owned()]
        } else {
            Vec::new()
        },
        files: Files::new(),
        next_task: 0,
    };
    for _ in 0..(1 + rng.below(5)) {
        let task = new_task(rng, &spec);
        spec.tasks.push(task);
        spec.next_task += 1;
    }
    for _ in 0..rng.below(3) {
        if let Some(over) = new_override(rng, &spec) {
            spec.overrides.push(over);
        }
    }
    for _ in 0..(3 + rng.below(10)) {
        if let Some(path) = random_path(rng, &spec) {
            let bytes = content(&path, "base");
            spec.files.insert(path, bytes);
        }
    }
    spec
}

/// One random edit of the head.
fn edit(rng: &mut Rng, spec: &mut Spec) {
    let files: Vec<String> = spec.files.keys().cloned().collect();
    match rng.below(15) {
        0 => {
            if let Some(path) = rng.pick(&files)
                && let Some(bytes) = spec.files.get_mut(path)
            {
                bytes.extend_from_slice(b"# edit\n");
            }
        }
        1 => {
            if let Some(path) = random_path(rng, spec) {
                let bytes = content(&path, "added");
                spec.files.insert(path, bytes);
            }
        }
        2 => {
            if let Some(path) = rng.pick(&files) {
                spec.files.remove(path);
            }
        }
        3 => {
            if let (Some(from), Some(to)) = (rng.pick(&files).cloned(), random_path(rng, spec))
                && let Some(bytes) = spec.files.remove(&from)
            {
                spec.files.insert(to, bytes);
            }
        }
        4 => {
            let index = rng.below(spec.tasks.len());
            if let Some(task) = spec.tasks.get_mut(index) {
                task.run.push_str(" --changed");
            }
        }
        5 => {
            let index = rng.below(spec.tasks.len());
            let entry = rng.pick(&INPUTS).map(|s| (*s).to_owned());
            if let (Some(task), Some(entry)) = (spec.tasks.get_mut(index), entry) {
                if task.inputs.is_empty() || rng.chance(50) {
                    task.inputs.push(entry);
                } else {
                    task.inputs.pop();
                }
            }
        }
        6 => {
            let index = rng.below(spec.tasks.len());
            let number = spec.tasks.get(index).map_or(0, |t| task_number(&t.name));
            let entry = need(rng, spec, number);
            if let (Some(task), Some(entry)) = (spec.tasks.get_mut(index), entry) {
                if task.needs.is_empty() || rng.chance(50) {
                    if !task.needs.contains(&entry) {
                        task.needs.push(entry);
                    }
                } else {
                    task.needs.pop();
                }
            }
        }
        7 => {
            let task = new_task(rng, spec);
            spec.tasks.push(task);
            spec.next_task += 1;
        }
        8 => {
            if spec.tasks.len() > 1
                && let Some(task) = spec.tasks.pop()
            {
                spec.overrides.retain(|o| o.task != task.name);
            }
        }
        9 => {
            if spec.overrides.is_empty() || rng.chance(50) {
                if let Some(over) = new_override(rng, spec) {
                    spec.overrides.push(over);
                }
            } else {
                spec.overrides.pop();
            }
        }
        10 => {
            if rng.chance(50) {
                if spec.env_pass.is_empty() {
                    spec.env_pass.push("CI".to_owned());
                } else {
                    spec.env_pass.clear();
                }
            } else if spec.env_files.is_empty() {
                spec.env_files.push("ci.env".to_owned());
            } else {
                spec.env_files.clear();
            }
        }
        11 => {
            let index = rng.below(spec.versions.len());
            if let Some(version) = spec.versions.get_mut(index) {
                *version += 1;
            }
        }
        12 => {
            let k = rng.below(spec.npm.len());
            if k > 0 {
                let to = rng.below(k);
                if let Some(deps) = spec.npm.get_mut(k)
                    && !deps.contains(&to)
                {
                    deps.push(to);
                }
            }
        }
        13 => {
            let index = rng.below(spec.tasks.len());
            let selector = rng.pick(&SELECTORS).map(|s| (*s).to_owned());
            if let Some(task) = spec.tasks.get_mut(index) {
                task.selector = selector;
            }
        }
        _ => {
            if spec.depends_on.is_empty() || rng.chance(50) {
                if spec.crates > 0 {
                    let pair = (rng.below(spec.npm.len()), rng.below(spec.crates));
                    if !spec.depends_on.contains(&pair) {
                        spec.depends_on.push(pair);
                    }
                }
            } else {
                spec.depends_on.pop();
            }
        }
    }
}

fn list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("{i:?}")).collect();
    format!("[{}]", quoted.join(", "))
}

fn render(spec: &Spec) -> Files {
    let mut files = spec.files.clone();
    files.insert(
        "package.json".to_owned(),
        b"{\n  \"name\": \"gen\",\n  \"private\": true,\n  \"workspaces\": [\"p/*\"]\n}\n".to_vec(),
    );
    for (k, deps) in spec.npm.iter().enumerate() {
        let deps: Vec<String> = deps
            .iter()
            .map(|d| format!("\"@g/p{d}\": \"workspace:*\""))
            .collect();
        let version = spec.versions.get(k).copied().unwrap_or(1);
        files.insert(
            format!("p/{k}/package.json"),
            format!(
                "{{\n  \"name\": \"@g/p{k}\",\n  \"version\": \"{version}.0.0\",\n  \"dependencies\": {{ {} }}\n}}\n",
                deps.join(", ")
            )
            .into_bytes(),
        );
    }
    for k in 0..spec.crates {
        files.insert(
            format!("c/{k}/Cargo.toml"),
            format!("[package]\nname = \"c{k}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
                .into_bytes(),
        );
    }
    let mut text = String::from(
        "schema = 1\n\n[kinds.lib]\npaths = [\"p/*\"]\n\n[kinds.crate]\npaths = [\"c/*\"]\n",
    );
    if !spec.env_pass.is_empty() || !spec.env_files.is_empty() {
        text.push_str("\n[env]\n");
        if !spec.env_pass.is_empty() {
            text += &format!("pass = {}\n", list(&spec.env_pass));
        }
        if !spec.env_files.is_empty() {
            text += &format!("files = {}\n", list(&spec.env_files));
        }
    }
    let mut depends: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (from, to) in &spec.depends_on {
        depends
            .entry(*from)
            .or_default()
            .push(format!("cargo:c{to}"));
    }
    for (from, to) in depends {
        text += &format!("\n[project.\"p/{from}\"]\ndepends_on = {}\n", list(&to));
    }
    for task in &spec.tasks {
        text += &format!("\n[tasks.{}]\n", task.name);
        if let Some(selector) = &task.selector {
            text += &format!("for = {selector:?}\n");
        }
        text += &format!("run = {:?}\n", task.run);
        if !task.inputs.is_empty() {
            text += &format!("inputs = {}\n", list(&task.inputs));
        }
        if !task.needs.is_empty() {
            text += &format!("needs = {}\n", list(&task.needs));
        }
        if !task.env_files.is_empty() {
            text += &format!("env = {{ files = {} }}\n", list(&task.env_files));
        }
    }
    for over in &spec.overrides {
        text += &format!("\n[project.{:?}.tasks.{}]\n", over.project, over.task);
        if let Some(run) = &over.run {
            text += &format!("run = {run:?}\n");
        }
        if let Some(inputs) = &over.inputs {
            text += &format!("inputs = {}\n", list(inputs));
        }
        if let Some(needs) = &over.needs {
            text += &format!("needs = {}\n", list(needs));
        }
    }
    files.insert("codebase.toml".to_owned(), text.into_bytes());
    files
}

/// A generated case: the base, and the head made from it by random edits.
pub struct Case {
    pub seed: u64,
    pub base: Files,
    pub head: Files,
}

pub fn case(seed: u64) -> Case {
    let mut rng = Rng::new(seed);
    let base_spec = spec(&mut rng);
    let mut head_spec = base_spec.clone();
    let edits = if rng.chance(5) { 0 } else { 1 + rng.below(4) };
    for _ in 0..edits {
        edit(&mut rng, &mut head_spec);
    }
    Case {
        seed,
        base: render(&base_spec),
        head: render(&head_spec),
    }
}

/// `files` with every file changed: its bytes, and a comment at the end of the contract.
pub fn every_file_changed(files: &Files) -> Files {
    files
        .iter()
        .map(|(path, bytes)| {
            let mut bytes = bytes.clone();
            if path.ends_with(".json") {
                // Still JSON: a space before the last brace.
                if let Some(at) = bytes.iter().rposition(|b| *b == b'}') {
                    bytes.insert(at, b' ');
                }
            } else {
                bytes.extend_from_slice(b"\n# changed\n");
            }
            (path.clone(), bytes)
        })
        .collect()
}

/// The paths whose bytes differ between two states, sorted.
pub fn changed(base: &Files, head: &Files) -> Vec<String> {
    let mut out: Vec<String> = base
        .keys()
        .chain(head.keys())
        .filter(|path| base.get(*path) != head.get(*path))
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// One state read as `codebase plan` reads it: the contract and the model.
pub struct Side {
    pub text: String,
    pub contract: Contract,
    pub workspace: Workspace,
}

impl Side {
    pub fn new(files: &Files) -> Result<Self, String> {
        let text = files
            .get("codebase.toml")
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .ok_or("no codebase.toml")?;
        let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
        let mut source = MemorySource::new();
        for (path, bytes) in files {
            source.insert(path.clone(), bytes.clone());
        }
        let workspace =
            build_workspace(&contract, Some(&text), &source).map_err(|d| format!("{d:?}"))?;
        Ok(Self {
            text,
            contract,
            workspace,
        })
    }

    pub fn sources(&self) -> [Source<'_>; 1] {
        [Source {
            layer: None,
            file: "codebase.toml",
            text: &self.text,
        }]
    }

    pub fn repository<'a>(&'a self, sources: &'a [Source<'a>]) -> Repository<'a> {
        Repository {
            contract: &self.contract,
            sources,
            workspace: &self.workspace,
            engines: &[],
        }
    }
}

/// The task names of a resolved repository, sorted, each once: the targets that plan every
/// task.
pub fn task_names(tasks: &[codebase_plan::Task]) -> Vec<String> {
    let mut names: Vec<String> = tasks.iter().map(|t| t.name.clone()).collect();
    names.sort();
    names.dedup();
    names
}
