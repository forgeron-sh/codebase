//! Milestone J1 acceptance check (MIS-0025): the resolved tasks are the expected ones.
//!
//! Each fixture repository under `tests/fixtures/plan/` holds a `codebase.toml` and the npm
//! manifests of a few projects; the model is built from bytes, with no disk access by the
//! crate under test. The expected tasks, with their provenance, are written by hand in
//! `tests/expect/plan/resolve-*.json` and compared byte for byte.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, merge, parse};
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Command, Repository, Source, Task, resolve};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir(name: &str) -> PathBuf {
    root().join("tests/fixtures/plan").join(name)
}

/// Every file of a fixture, with `/` separators on every operating system.
fn load(name: &str) -> Result<MemorySource, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, out: &mut MemorySource) -> Result<(), Box<dyn Error>> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(root, &path, out)?;
            } else {
                let relative = path.strip_prefix(root)?;
                let parts: Vec<&str> = relative
                    .components()
                    .filter_map(|c| c.as_os_str().to_str())
                    .collect();
                out.insert(parts.join("/"), fs::read(&path)?);
            }
        }
        Ok(())
    }
    let dir = fixture_dir(name);
    let mut source = MemorySource::new();
    walk(&dir, &dir, &mut source)?;
    Ok(source)
}

fn read(name: &str, file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(fixture_dir(name).join(file))?)
}

fn workspace(name: &str, contract: &Contract, text: &str) -> Result<Workspace, Box<dyn Error>> {
    build_workspace(contract, Some(text), &load(name)?).map_err(|d| format!("{name}: {d:?}").into())
}

fn json(tasks: &[Task]) -> Result<String, Box<dyn Error>> {
    Ok(serde_json::to_string_pretty(tasks)? + "\n")
}

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root().join("tests/expect/plan").join(file),
    )?)
}

fn resolve_overrides() -> Result<Vec<Task>, Box<dyn Error>> {
    let text = read("resolve", "codebase.toml")?;
    let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
    let workspace = workspace("resolve", &contract, &text)?;
    let sources = [Source {
        layer: None,
        file: "codebase.toml",
        text: &text,
    }];
    let repository = Repository {
        contract: &contract,
        sources: &sources,
        workspace: &workspace,
        engines: &[],
    };
    resolve(&repository).map_err(|e| format!("{e:#?}").into())
}

fn task<'t>(tasks: &'t [Task], id: &str) -> Result<&'t Task, Box<dyn Error>> {
    tasks
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("no task {id}").into())
}

#[test]
fn a_task_is_instantiated_for_the_projects_its_for_matches_and_no_other() -> Test {
    let tasks = resolve_overrides()?;
    let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "apps/web#deploy",
            "apps/web#test",
            "packages/legacy#build",
            "packages/legacy#lint",
            "packages/tools#build",
            "packages/ui#build",
            "packages/ui#test",
        ]
    );
    // `test` is for TypeScript: packages/tools and packages/legacy are JavaScript.
    assert!(ids.iter().all(|id| *id != "packages/tools#test"));
    // `deploy` has no `for`: only the project that defines its own has one.
    assert!(ids.iter().all(|id| *id != "packages/ui#deploy"));
    Ok(())
}

#[test]
fn an_override_replaces_scalars_and_run_clears_script() -> Test {
    let tasks = resolve_overrides()?;
    let ui = task(&tasks, "packages/ui#build")?;
    assert_eq!(ui.command, Command::Run("vite build".to_owned()));
    assert_eq!(ui.timeout.as_deref(), Some("10m"));
    assert_eq!(ui.retries, Some(1));
    let web = task(&tasks, "apps/web#test")?;
    assert_eq!(web.command, Command::Run("playwright test".to_owned()));
    assert!(!web.provenance.contains_key("script"));
    assert_eq!(web.cache, Some(true));
    Ok(())
}

#[test]
fn ready_when_and_interactive_are_resolved_with_their_provenance() -> Test {
    let tasks = resolve_overrides()?;
    let web = task(&tasks, "apps/web#test")?;
    let ready = web.ready_when.as_ref().ok_or("no ready_when")?;
    assert_eq!(ready.port, Some(3000));
    assert_eq!(ready.timeout.as_deref(), Some("10s"));
    assert_eq!(ready.log, None);
    assert_eq!(web.interactive, Some(false));
    for field in ["ready_when", "interactive"] {
        assert!(web.provenance.contains_key(field), "{field}");
    }
    // A contract that does not state them leaves them absent: nothing is filled in.
    let ui = task(&tasks, "packages/ui#build")?;
    assert_eq!(ui.ready_when, None);
    assert_eq!(ui.interactive, None);
    assert!(!ui.provenance.contains_key("ready_when"));
    Ok(())
}

/// `ready_when` is replaced as a whole by the table of a project override (as `resources`):
/// the port of `[tasks.t]` does not survive the `log` of `[project."packages/a".tasks.t]`.
/// Between two texts of `[tasks.t]` the contract merge goes by key (DEC-0016), as it does for
/// `resources`. `interactive` is a scalar override.
#[test]
fn a_project_override_replaces_the_ready_when_table_whole() -> Test {
    let layer = "schema = 1\n\n[tasks.t]\nfor = \"*\"\nrun = \"x\"\npersistent = true\n\
        ready_when = { port = 3000, timeout = \"5s\" }\ninteractive = true\n";
    let own = format!(
        "{KINDS}[project.\"packages/a\".tasks.t]\nready_when = {{ log = \"ready\" }}\n\
        interactive = false\n"
    );
    let tasks = resolve_texts(Some(layer), &own)?.map_err(|e| format!("{e:#?}"))?;
    let a = task(&tasks, "packages/a#t")?;
    let ready = a.ready_when.as_ref().ok_or("no ready_when")?;
    assert_eq!(ready.log.as_deref(), Some("ready"));
    assert_eq!(ready.port, None);
    assert_eq!(ready.timeout, None);
    assert_eq!(a.interactive, Some(false));
    let origin = |field: &str| {
        a.provenance
            .get(field)
            .map(|o| o.iter().map(ToString::to_string).collect::<Vec<_>>())
    };
    assert_eq!(
        origin("ready_when"),
        Some(vec!["codebase.toml:7".to_owned()])
    );
    assert_eq!(
        origin("interactive"),
        Some(vec!["codebase.toml:8".to_owned()])
    );
    // The other project keeps the table of the layer.
    let b = task(&tasks, "packages/b#t")?;
    assert_eq!(b.ready_when.as_ref().and_then(|r| r.port), Some(3000));
    assert_eq!(b.interactive, Some(true));
    Ok(())
}

#[test]
fn inputs_are_concatenated_unless_replaced_and_other_lists_are_replaced() -> Test {
    let tasks = resolve_overrides()?;
    let ui = task(&tasks, "packages/ui#build")?;
    assert_eq!(ui.inputs, ["src/**", "tsconfig.json", "vite.config.ts"]);
    assert_eq!(ui.outputs, ["out/**"]);
    let tools = task(&tasks, "packages/tools#build")?;
    assert_eq!(tools.inputs, ["bin/**"]);
    assert!(tools.protected.is_empty());
    assert_eq!(
        tools.resources.as_ref().and_then(|r| r.memory.as_deref()),
        Some("1GiB")
    );
    assert_eq!(tools.resources.as_ref().and_then(|r| r.cpus), None);
    Ok(())
}

#[test]
fn the_resolved_tasks_equal_the_golden_with_provenance() -> Test {
    let tasks = resolve_overrides()?;
    assert_eq!(json(&tasks)?, expected("resolve-overrides.json")?);
    Ok(())
}

/// A task given by a layer and completed by the repository: the merge of `codebase check`
/// (the fragment, then the repository's own contract), and the provenance of each text.
#[test]
fn a_task_of_a_layer_carries_the_provenance_of_the_layer() -> Test {
    let fragment_text = read("layered", "layer/rules/checks/rule.toml")?;
    let own_text = read("layered", "codebase.toml")?;
    let fragment = parse(&fragment_text).map_err(|d| format!("{d:?}"))?;
    let own = parse(&own_text).map_err(|d| format!("{d:?}"))?;
    let base = Contract {
        schema: 1,
        ..Contract::default()
    };
    let merged = merge(&base, &fragment).map_err(|d| format!("{d:?}"))?;
    let merged = merge(&merged, &own).map_err(|d| format!("{d:?}"))?;
    let workspace = workspace("layered", &merged, &own_text)?;
    let sources = [
        Source {
            layer: Some("path:layer"),
            file: "rules/checks/rule.toml",
            text: &fragment_text,
        },
        Source {
            layer: None,
            file: "codebase.toml",
            text: &own_text,
        },
    ];
    let repository = Repository {
        contract: &merged,
        sources: &sources,
        workspace: &workspace,
        engines: &[],
    };
    let tasks = resolve(&repository).map_err(|e| format!("{e:#?}"))?;
    assert_eq!(json(&tasks)?, expected("resolve-layered.json")?);
    Ok(())
}

/// Resolves a layer fragment (when given) and the repository's own contract, merged as
/// `codebase check` merges them, over the projects of the `layered` fixture (`packages/a`,
/// `packages/b`).
fn resolve_texts(
    layer: Option<&str>,
    own: &str,
) -> Result<Result<Vec<Task>, Vec<codebase_plan::Error>>, Box<dyn Error>> {
    let mut merged = Contract {
        schema: 1,
        ..Contract::default()
    };
    if let Some(text) = layer {
        let fragment = parse(text).map_err(|d| format!("{d:?}"))?;
        merged = merge(&merged, &fragment).map_err(|d| format!("{d:?}"))?;
    }
    let contract = parse(own).map_err(|d| format!("{d:?}"))?;
    merged = merge(&merged, &contract).map_err(|d| format!("{d:?}"))?;
    let workspace = workspace("layered", &merged, own)?;
    let mut sources = Vec::new();
    if let Some(text) = layer {
        sources.push(Source {
            layer: Some("path:layer"),
            file: "rules/r/rule.toml",
            text,
        });
    }
    sources.push(Source {
        layer: None,
        file: "codebase.toml",
        text: own,
    });
    let repository = Repository {
        contract: &merged,
        sources: &sources,
        workspace: &workspace,
        engines: &[],
    };
    Ok(resolve(&repository))
}

const KINDS: &str = "schema = 1\n\n[kinds.package]\npaths = [\"packages/*\"]\n\n";

/// The command of an override written both by a layer and by the repository: the text merged
/// last, the repository's, sets it, whichever of `run` and `script` each one uses.
#[test]
fn the_repository_s_command_wins_over_the_layer_s_in_the_same_override() -> Test {
    let layer = "schema = 1\n\n\
        [project.\"packages/a\".tasks.t]\nscript = \"from-layer\"\n\n\
        [project.\"packages/b\".tasks.t]\nrun = \"from-layer\"\n";
    let own = format!(
        "{KINDS}[tasks.t]\nfor = \"kind:package\"\nrun = \"x\"\n\n\
        [project.\"packages/a\".tasks.t]\nrun = \"from-repo\"\n\n\
        [project.\"packages/b\".tasks.t]\nscript = \"from-repo\"\n"
    );
    let tasks = resolve_texts(Some(layer), &own)?.map_err(|e| format!("{e:#?}"))?;
    let a = task(&tasks, "packages/a#t")?;
    assert_eq!(a.command, Command::Run("from-repo".to_owned()));
    assert!(!a.provenance.contains_key("script"));
    assert_eq!(
        a.provenance
            .get("run")
            .map(|o| o.iter().map(ToString::to_string).collect::<Vec<_>>()),
        Some(vec!["codebase.toml:11".to_owned()])
    );
    let b = task(&tasks, "packages/b#t")?;
    assert_eq!(b.command, Command::Script("from-repo".to_owned()));
    assert!(!b.provenance.contains_key("run"));
    Ok(())
}

/// The same with no inherited task: the override stands alone.
#[test]
fn the_repository_s_command_wins_in_an_override_that_stands_alone() -> Test {
    let layer = "schema = 1\n\n[project.\"packages/a\".tasks.t]\nscript = \"from-layer\"\n";
    let own = "schema = 1\n\n[project.\"packages/a\".tasks.t]\nrun = \"from-repo\"\n";
    let tasks = resolve_texts(Some(layer), own)?.map_err(|e| format!("{e:#?}"))?;
    let a = task(&tasks, "packages/a#t")?;
    assert_eq!(a.command, Command::Run("from-repo".to_owned()));
    assert!(!a.provenance.contains_key("script"));
    Ok(())
}

#[test]
fn an_override_s_script_clears_an_inherited_run_and_the_reverse() -> Test {
    let own = format!(
        "{KINDS}[tasks.t]\nfor = \"kind:package\"\nrun = \"inherited\"\n\n\
        [tasks.u]\nfor = \"kind:package\"\nscript = \"inherited\"\n\n\
        [project.\"packages/a\".tasks.t]\nscript = \"own\"\n\n\
        [project.\"packages/a\".tasks.u]\nrun = \"own\"\n"
    );
    let tasks = resolve_texts(None, &own)?.map_err(|e| format!("{e:#?}"))?;
    let t = task(&tasks, "packages/a#t")?;
    assert_eq!(t.command, Command::Script("own".to_owned()));
    assert!(!t.provenance.contains_key("run"));
    let u = task(&tasks, "packages/a#u")?;
    assert_eq!(u.command, Command::Run("own".to_owned()));
    assert!(!u.provenance.contains_key("script"));
    // packages/b keeps the inherited commands.
    assert_eq!(
        task(&tasks, "packages/b#t")?.command,
        Command::Run("inherited".to_owned())
    );
    Ok(())
}

/// In `[tasks.<name>]` itself, a layer's `run` and the repository's `script` are both kept by
/// the merge: the task is refused (CBK-0523), in both directions.
#[test]
fn run_and_script_from_a_layer_and_the_repository_in_the_task_table_are_refused() -> Test {
    for (layer_key, own_key) in [("run", "script"), ("script", "run")] {
        let layer = format!("schema = 1\n\n[tasks.t]\nfor = \"*\"\n{layer_key} = \"l\"\n");
        let own = format!("schema = 1\n\n[tasks.t]\n{own_key} = \"r\"\n");
        let errors = resolve_texts(Some(&layer), &own)?.err().unwrap_or_default();
        let found: Vec<&str> = errors.iter().map(|e| e.code).collect();
        assert_eq!(
            found,
            [codebase_plan::codes::COMMAND, codebase_plan::codes::COMMAND],
            "{layer_key}/{own_key}"
        );
    }
    Ok(())
}

/// `"!replace"` is a marker only as the first entry of an override's `inputs`; anywhere else,
/// and a second one after it, it is kept as a literal input.
#[test]
fn a_misplaced_or_repeated_replace_marker_is_kept_as_a_literal_input() -> Test {
    let own = format!(
        "{KINDS}[tasks.t]\nfor = \"kind:package\"\nrun = \"r\"\ninputs = [\"src/**\"]\n\n\
        [project.\"packages/a\".tasks.t]\ninputs = [\"x\", \"!replace\"]\n\n\
        [project.\"packages/b\".tasks.t]\ninputs = [\"!replace\", \"!replace\", \"y\"]\n"
    );
    let tasks = resolve_texts(None, &own)?.map_err(|e| format!("{e:#?}"))?;
    assert_eq!(
        task(&tasks, "packages/a#t")?.inputs,
        ["src/**", "x", "!replace"]
    );
    assert_eq!(task(&tasks, "packages/b#t")?.inputs, ["!replace", "y"]);
    Ok(())
}
