//! Milestone J2 acceptance check (MIS-0025): the graph of targets and its refusals.
//!
//! The fixture repositories are under `tests/fixtures/plan/`; the expected orders and the
//! expected cycle reports are written by hand in `tests/expect/plan/graph-*.txt` and
//! `cycle-*.txt`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, parse};
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Plan, Repository, Source, codes, plan, resolve};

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

/// A fixture: its contract, the text of the contract and its model.
struct Fixture {
    text: String,
    contract: Contract,
    workspace: Workspace,
}

impl Fixture {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        let text = fs::read_to_string(fixture_dir(name).join("codebase.toml"))?;
        let contract = parse(&text).map_err(|d| format!("{name}: {d:?}"))?;
        let workspace = build_workspace(&contract, Some(&text), &load(name)?)
            .map_err(|d| format!("{name}: {d:?}"))?;
        Ok(Self {
            text,
            contract,
            workspace,
        })
    }

    /// The projects of a fixture with another contract.
    fn with_text(name: &str, text: &str) -> Result<Self, Box<dyn Error>> {
        let contract = parse(text).map_err(|d| format!("{name}: {d:?}"))?;
        let workspace = build_workspace(&contract, Some(text), &load(name)?)
            .map_err(|d| format!("{name}: {d:?}"))?;
        Ok(Self {
            text: text.to_owned(),
            contract,
            workspace,
        })
    }

    fn plan(&self, targets: &[&str]) -> Result<Plan, Vec<codebase_plan::Error>> {
        let sources = [Source {
            layer: None,
            file: "codebase.toml",
            text: &self.text,
        }];
        let repository = Repository {
            contract: &self.contract,
            sources: &sources,
            workspace: &self.workspace,
            engines: &[],
        };
        plan(&repository, targets)
    }

    fn errors(&self, targets: &[&str]) -> Result<Vec<codebase_plan::Error>, Box<dyn Error>> {
        match self.plan(targets) {
            Ok(plan) => {
                Err(format!("a plan where errors were expected:\n{}", plan.to_text()).into())
            }
            Err(errors) => Ok(errors),
        }
    }
}

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root().join("tests/expect/plan").join(file),
    )?)
}

fn text(fixture: &Fixture, targets: &[&str]) -> Result<String, Box<dyn Error>> {
    let plan = fixture.plan(targets).map_err(|errors| {
        errors
            .iter()
            .map(codebase_plan::Error::render)
            .collect::<String>()
    })?;
    Ok(plan.to_text())
}

fn rendered(errors: &[codebase_plan::Error]) -> String {
    errors.iter().map(codebase_plan::Error::render).collect()
}

fn codes_of(errors: &[codebase_plan::Error]) -> Vec<&'static str> {
    errors.iter().map(|e| e.code).collect()
}

#[test]
fn the_closure_of_a_name_over_every_kind_of_needs_is_in_the_stable_order() -> Test {
    let fixture = Fixture::new("graph")?;
    // `deploy` needs `test` (same project) and `kind:*#codegen` (a selector, the apps
    // skipped); `test` needs `build` and `packages/core#codegen` (a project); `build` needs
    // `^build` (the dependency projects), and `codegen` in `packages/lib`.
    assert_eq!(text(&fixture, &["deploy"])?, expected("graph-deploy.txt")?);
    // A name selects every project that has the task.
    assert_eq!(text(&fixture, &["test"])?, expected("graph-test.txt")?);
    Ok(())
}

#[test]
fn a_target_can_name_a_project_or_a_selector_and_duplicates_are_merged() -> Test {
    let fixture = Fixture::new("graph")?;
    assert_eq!(
        text(&fixture, &["packages/lib#build"])?,
        expected("graph-project.txt")?
    );
    assert_eq!(
        text(&fixture, &["tag:deployable#build"])?,
        expected("graph-selector.txt")?
    );
    assert_eq!(
        text(
            &fixture,
            &["deploy", "apps/app#test", "npm:@graph/app#deploy"]
        )?,
        expected("graph-deploy.txt")?
    );
    Ok(())
}

#[test]
fn the_edges_follow_the_order_of_the_tasks() -> Test {
    let fixture = Fixture::new("graph")?;
    let plan = fixture
        .plan(&["packages/lib#build"])
        .map_err(|e| rendered(&e))?;
    let edges: Vec<(&str, &str)> = plan
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    assert_eq!(
        edges,
        [
            ("packages/lib#build", "packages/core#build"),
            ("packages/lib#build", "packages/lib#codegen"),
        ]
    );
    assert_eq!(plan.targets, ["packages/lib#build"]);
    Ok(())
}

#[test]
fn a_cycle_of_two_tasks_is_refused_with_its_path() -> Test {
    let errors = Fixture::new("cycle-two")?.errors(&["build"])?;
    assert_eq!(rendered(&errors), expected("cycle-two.txt")?);
    Ok(())
}

#[test]
fn a_cycle_through_a_dependency_project_is_refused_with_its_path() -> Test {
    let errors = Fixture::new("cycle-up")?.errors(&["packages/b#build"])?;
    assert_eq!(rendered(&errors), expected("cycle-up.txt")?);
    Ok(())
}

#[test]
fn a_task_that_needs_itself_is_refused() -> Test {
    let errors = Fixture::new("cycle-self")?.errors(&["build"])?;
    assert_eq!(rendered(&errors), expected("cycle-self.txt")?);
    // `resolve` refuses it too: the graph of the repository has a cycle.
    let fixture = Fixture::new("cycle-self")?;
    let sources = [Source {
        layer: None,
        file: "codebase.toml",
        text: &fixture.text,
    }];
    let repository = Repository {
        contract: &fixture.contract,
        sources: &sources,
        workspace: &fixture.workspace,
        engines: &[],
    };
    let errors = resolve(&repository).err().unwrap_or_default();
    assert_eq!(codes_of(&errors), [codes::CYCLE]);
    Ok(())
}

#[test]
fn every_needs_problem_of_a_contract_is_reported_with_its_code() -> Test {
    let errors = Fixture::new("errors")?.errors(&["build"])?;
    assert_eq!(
        codes_of(&errors),
        [
            codes::UNKNOWN_PROJECT,
            codes::UNKNOWN_TASK,
            codes::NO_PROJECT_SELECTED,
            codes::UNKNOWN_TASK,
        ],
        "{}",
        rendered(&errors)
    );
    for error in &errors {
        assert_eq!(
            error.origin.as_ref().map(ToString::to_string).as_deref(),
            Some("codebase.toml:9"),
            "{}",
            error.render()
        );
        assert!(error.what.starts_with("`packages/a#test` needs `"));
    }
    assert!(
        errors
            .iter()
            .any(|e| e.what.contains("project `packages/b` has no task `lint`"))
    );
    Ok(())
}

#[test]
fn every_target_problem_is_reported_with_its_code() -> Test {
    let errors = Fixture::new("graph")?.errors(&[
        "nothing",
        "packages/zzz#build",
        "tag:none#build",
        "packages/core#deploy",
        "a#b#c",
    ])?;
    assert_eq!(
        codes_of(&errors),
        [
            codes::EMPTY_TARGET,
            codes::UNKNOWN_PROJECT,
            codes::NO_PROJECT_SELECTED,
            codes::EMPTY_TARGET,
            codes::INVALID_REFERENCE,
        ],
        "{}",
        rendered(&errors)
    );
    let first = errors.first().map(|e| e.what.as_str()).unwrap_or_default();
    assert!(
        first.contains("`build`, `codegen`, `deploy`, `test`"),
        "{first}"
    );
    Ok(())
}

#[test]
fn a_target_problem_and_a_contract_problem_are_both_reported() -> Test {
    let errors = Fixture::new("errors")?.errors(&["nothing"])?;
    let found = codes_of(&errors);
    assert_eq!(found.len(), 5, "{}", rendered(&errors));
    assert_eq!(found.last(), Some(&codes::EMPTY_TARGET));
    Ok(())
}

/// No control character of the repository reaches a terminal: in a task name, a `needs` entry
/// or a target, ESC, BEL and a newline are written `\u{..}`.
#[test]
fn control_characters_are_escaped_in_errors_and_in_the_text_plan() -> Test {
    let text = "schema = 1\n\n\
        [project.\"packages/a\".tasks.\"t\\u001b[31m\\u0007\\nx\"]\n\
        run = \"r\"\n\
        needs = [\"zz\\u001b\\u0007\\nq\"]\n\n\
        [project.\"packages/b\".tasks.\"ok\\u001b\\u0007\\ny\"]\nrun = \"r\"\n";
    let fixture = Fixture::with_text("layered", text)?;
    let errors = fixture.errors(&["target\u{1b}\u{7}\nz"])?;
    let shown = rendered(&errors);
    assert_eq!(
        codes_of(&errors),
        [codes::UNKNOWN_TASK, codes::EMPTY_TARGET],
        "{shown}"
    );
    for raw in ['\u{1b}', '\u{7}'] {
        assert!(!shown.contains(raw), "{shown:?}");
    }
    // One line per part of an error: no line starts with the text after a newline.
    assert!(
        !shown
            .lines()
            .any(|l| l.starts_with('x') || l.starts_with('q') || l.starts_with('z')),
        "{shown}"
    );
    assert!(
        shown.contains("packages/a#t\\u{1b}[31m\\u{7}\\u{a}x"),
        "{shown}"
    );
    assert!(shown.contains("zz\\u{1b}\\u{7}\\u{a}q"), "{shown}");

    let valid = "schema = 1\n\n\
        [project.\"packages/b\".tasks.\"ok\\u001b\\u0007\\ny\"]\nrun = \"r\"\n";
    let plan = Fixture::with_text("layered", valid)?
        .plan(&["packages/b#ok\u{1b}\u{7}\ny"])
        .map_err(|e| rendered(&e))?;
    let lines = plan.to_text();
    assert_eq!(lines, "packages/b#ok\\u{1b}\\u{7}\\u{a}y\n");
    Ok(())
}
