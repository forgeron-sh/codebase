//! Milestone J3 acceptance check (MIS-0041): the plan carries `reports`.
//!
//! `reports` is resolved and overridden as `outputs` is: inherited from `[tasks.<name>]`,
//! replaced whole by an override that states it, with its provenance. A task with `reports`
//! has them in its JSON; a task without has no `reports` key, so that the plan of every
//! contract without `reports` is unchanged (the goldens of `tests/expect/plan/` are compared
//! by the other tests of this crate).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::parse;
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Repository, Source, Task, resolve};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files of the `resolve` fixture, with `/` separators.
fn load() -> Result<MemorySource, Box<dyn Error>> {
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
    let dir = root().join("tests/fixtures/plan/resolve");
    let mut source = MemorySource::new();
    walk(&dir, &dir, &mut source)?;
    Ok(source)
}

/// The tasks of the `resolve` fixture with `extra` appended to its contract.
fn tasks_with(extra: &str) -> Result<Vec<Task>, Box<dyn Error>> {
    let base = fs::read_to_string(root().join("tests/fixtures/plan/resolve/codebase.toml"))?;
    let text = format!("{}\n{extra}", base.replace("\r\n", "\n"));
    let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
    let workspace: Workspace =
        build_workspace(&contract, Some(&text), &load()?).map_err(|d| format!("{d:?}"))?;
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

/// The `resolve` fixture with `reports` on `[tasks.test]` and an override for `apps/web`.
const EXTRA: &str = "[tasks.lint]\nfor = \"kind:package\"\nrun = \"eslint .\"\nreports = [\"junit:lint/*.xml\"]\n\n\
                     [project.\"packages/ui\".tasks.lint]\nreports = [\"junit:reports/eslint.xml\"]\n\n\
                     [project.\"packages/tools\".tasks.lint]\ntimeout = \"1m\"\n";

#[test]
fn reports_are_inherited_and_replaced_by_an_override() -> Test {
    let tasks = tasks_with(EXTRA)?;
    let tools = task(&tasks, "packages/tools#lint")?;
    assert_eq!(tools.reports, ["junit:lint/*.xml"]);
    let ui = task(&tasks, "packages/ui#lint")?;
    assert_eq!(ui.reports, ["junit:reports/eslint.xml"]);
    // Where each was written.
    let line = |task: &Task| {
        task.provenance
            .get("reports")
            .and_then(|o| o.first())
            .map(|o| o.line)
    };
    let base_lines = fs::read_to_string(root().join("tests/fixtures/plan/resolve/codebase.toml"))?
        .replace("\r\n", "\n")
        .lines()
        .count();
    let first = u32::try_from(base_lines)?;
    assert_eq!(line(tools), Some(first + 5));
    assert_eq!(line(ui), Some(first + 8));
    assert_eq!(ui.provenance.get("reports").map(Vec::len), Some(1));
    Ok(())
}

#[test]
fn the_json_of_a_task_has_reports_only_when_set() -> Test {
    let tasks = tasks_with(EXTRA)?;
    let ui = serde_json::to_value(task(&tasks, "packages/ui#lint")?)?;
    assert_eq!(
        ui["reports"],
        serde_json::json!(["junit:reports/eslint.xml"])
    );
    let build = serde_json::to_value(task(&tasks, "packages/ui#build")?)?;
    assert!(build.get("reports").is_none(), "{build}");
    // The order of the keys: `reports` follows `outputs`.
    let text = serde_json::to_string(task(&tasks, "packages/ui#lint")?)?;
    let outputs = text.find("\"outputs\"").ok_or("no outputs")?;
    let reports = text.find("\"reports\"").ok_or("no reports")?;
    let needs = text.find("\"needs\"").ok_or("no needs")?;
    assert!(outputs < reports && reports < needs, "{text}");
    Ok(())
}
