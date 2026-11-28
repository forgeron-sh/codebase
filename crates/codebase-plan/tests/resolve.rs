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
    };
    let tasks = resolve(&repository).map_err(|e| format!("{e:#?}"))?;
    assert_eq!(json(&tasks)?, expected("resolve-layered.json")?);
    Ok(())
}
