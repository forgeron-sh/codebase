//! Milestone J1 acceptance check (MIS-0033): a workflow of the contract, `[workflows.<name>]
//! steps = [...]`, is planned as the union of the targets of its steps, de-duplicated, as one
//! graph (`design/02`); `codebase:check` is a built-in step; the problems of a workflow are
//! refused with their code and the step's position.
//!
//! The fixture repository is `tests/fixtures/plan/workflow/`. The plan is read through its
//! JSON form, so that these checks name the fields of `codebase-plan/1`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_ecosystems::build_workspace;
use codebase_model::contract::{Contract, StepEntry, Workflow, parse};
use codebase_model::{MemorySource, Workspace};
use codebase_plan::{Plan, Repository, Source, plan};
use serde_json::{Value, json};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("tests/fixtures/plan/workflow")
}

/// Every file of the fixture, with `/` separators on every operating system.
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
    let dir = fixture_dir();
    let mut source = MemorySource::new();
    walk(&dir, &dir, &mut source)?;
    Ok(source)
}

struct Fixture {
    text: String,
    contract: Contract,
    workspace: Workspace,
}

impl Fixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        Self::with_text(&fs::read_to_string(fixture_dir().join("codebase.toml"))?)
    }

    /// The projects of the fixture with another contract.
    fn with_text(text: &str) -> Result<Self, Box<dyn Error>> {
        let contract = parse(text).map_err(|d| format!("{d:?}"))?;
        let workspace =
            build_workspace(&contract, Some(text), &load()?).map_err(|d| format!("{d:?}"))?;
        Ok(Self {
            text: text.to_owned(),
            contract,
            workspace,
        })
    }

    /// The fixture with `more` appended to its contract.
    fn with_more(more: &str) -> Result<Self, Box<dyn Error>> {
        let text = fs::read_to_string(fixture_dir().join("codebase.toml"))?;
        Self::with_text(&format!("{text}{more}"))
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

    fn json(&self, targets: &[&str]) -> Result<Value, Box<dyn Error>> {
        let plan = self.plan(targets).map_err(|errors| rendered(&errors))?;
        Ok(serde_json::from_str(&plan.to_json())?)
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

fn rendered(errors: &[codebase_plan::Error]) -> String {
    errors.iter().map(codebase_plan::Error::render).collect()
}

/// The ids of the tasks of a plan, in order.
fn ids(json: &Value) -> Vec<String> {
    json["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| task["id"].as_str().map(str::to_owned))
        .collect()
}

/// The task `id` of a plan.
fn task<'j>(json: &'j Value, id: &str) -> &'j Value {
    json["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|task| task["id"] == id)
        .unwrap_or(&Value::Null)
}

fn step(workflow: &str, position: u32, text: &str) -> Value {
    json!({"workflow": workflow, "position": position, "step": text})
}

#[test]
fn a_workflow_is_the_union_of_its_steps_planned_once_as_one_graph() -> Test {
    let fixture = Fixture::new()?;
    let json = fixture.json(&["check"])?;
    // `lint` (every project), `app#test` (with `app#build` and the builds it needs through
    // `^build`), `tag:ui#build`, and `lib#lint` again: each task once, in the order of the
    // graph, ties by project then name, as for a list of targets.
    assert_eq!(
        ids(&json),
        [
            "app#lint",
            "lib#build",
            "lib#lint",
            "ui#build",
            "app#build",
            "app#test",
            "ui#lint"
        ]
    );
    assert_eq!(json["targets"], json!(["check"]));
    assert_eq!(
        fixture
            .plan(&["check"])
            .map_err(|e| rendered(&e))?
            .to_text(),
        "app#lint\nlib#build\nlib#lint\nui#build  needs lib#build\napp#build  needs lib#build, ui#build\napp#test  needs app#build\nui#lint\n"
    );
    // The steps that selected each task; a task that only a `needs` brings has none.
    assert_eq!(
        task(&json, "lib#lint")["workflow_steps"],
        json!([step("check", 1, "lint"), step("check", 4, "lib#lint")])
    );
    assert_eq!(
        task(&json, "app#lint")["workflow_steps"],
        json!([step("check", 1, "lint")])
    );
    assert_eq!(
        task(&json, "app#test")["workflow_steps"],
        json!([step("check", 2, "app#test")])
    );
    assert_eq!(
        task(&json, "ui#build")["workflow_steps"],
        json!([step("check", 3, "tag:ui#build")])
    );
    assert!(task(&json, "app#build").get("workflow_steps").is_none());
    assert!(task(&json, "lib#build").get("workflow_steps").is_none());
    // No built-in step: no `builtins`.
    assert!(json.get("builtins").is_none());
    Ok(())
}

#[test]
fn workflows_and_tasks_mix_on_the_command_line() -> Test {
    let fixture = Fixture::new()?;
    let json = fixture.json(&["check", "build", "ci"])?;
    assert_eq!(json["targets"], json!(["check", "build", "ci"]));
    assert_eq!(
        ids(&json),
        [
            "app#lint",
            "lib#build",
            "lib#lint",
            "ui#build",
            "app#build",
            "app#test",
            "ui#lint",
            "ui#test"
        ]
    );
    // `build` is a target of its own, not a step: `app#build` still has no step, and
    // `ui#build` keeps the step that selected it.
    assert!(task(&json, "app#build").get("workflow_steps").is_none());
    assert_eq!(
        task(&json, "ui#build")["workflow_steps"],
        json!([step("check", 3, "tag:ui#build")])
    );
    assert_eq!(
        task(&json, "ui#test")["workflow_steps"],
        json!([step("ci", 2, "ui#test")])
    );
    // A workflow named twice is planned once, its steps named once.
    let twice = fixture.json(&["check", "check"])?;
    assert_eq!(ids(&twice), ids(&fixture.json(&["check"])?));
    assert_eq!(
        task(&twice, "app#test")["workflow_steps"],
        json!([step("check", 2, "app#test")])
    );
    Ok(())
}

#[test]
fn codebase_check_is_a_built_in_step_with_no_project() -> Test {
    let fixture = Fixture::new()?;
    let json = fixture.json(&["ci"])?;
    assert_eq!(ids(&json), ["lib#build", "ui#build", "ui#test"]);
    assert_eq!(
        json["builtins"],
        json!([{"id": "codebase:check", "workflow_steps": [step("ci", 1, "codebase:check")]}])
    );
    // In the text it comes first: it needs nothing and nothing needs it.
    assert_eq!(
        fixture.plan(&["ci"]).map_err(|e| rendered(&e))?.to_text(),
        "codebase:check\nlib#build\nui#build  needs lib#build\nui#test  needs ui#build\n"
    );
    Ok(())
}

#[test]
fn a_step_that_selects_nothing_is_the_error_of_its_target_with_the_step() -> Test {
    let fixture = Fixture::with_more(
        "\n[workflows.bad]\nsteps = [\"lint\", \"nothing\", \"kind:app#build\", \"zzz#build\"]\n",
    )?;
    let errors = fixture.errors(&["bad"])?;
    let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
    assert_eq!(
        codes,
        ["CBK-0522", "CBK-0519", "CBK-0518"],
        "{}",
        rendered(&errors)
    );
    let text = rendered(&errors);
    assert!(
        text.contains(
            "error[CBK-0522]: workflow `bad`, step 2 (`nothing`): target `nothing` selects no task"
        ),
        "{text}"
    );
    assert!(
        text.contains("error[CBK-0519]: workflow `bad`, step 3 (`kind:app#build`)"),
        "{text}"
    );
    assert!(
        text.contains("error[CBK-0518]: workflow `bad`, step 4 (`zzz#build`)"),
        "{text}"
    );
    // Each where the step is written: the line of the list's entry.
    for error in &errors {
        let origin = error.origin.as_ref().ok_or("no origin")?;
        assert_eq!((origin.file.as_str(), origin.line), ("codebase.toml", 31));
    }
    // A workflow not named is not planned, and its steps are not read.
    assert!(fixture.plan(&["check"]).is_ok());
    Ok(())
}

/// The problems of a workflow that `codebase check` refuses in one text are refused in the
/// merged contract too, where a layer and the repository may each be valid alone.
#[test]
fn the_problems_of_a_workflow_in_the_merged_contract_are_refused() -> Test {
    let cases: [(&str, &[&str], &str); 4] = [
        ("test", &["build"], "workflow `test` has the name of a task"),
        (
            "all",
            &["check"],
            "workflow `all`, step 1 (`check`) names a workflow",
        ),
        ("empty", &[], "workflow `empty` has no steps"),
        (
            "other",
            &["lint", "codebase:lock"],
            "workflow `other`, step 2 (`codebase:lock`) is no built-in step; the built-ins are `codebase:check`",
        ),
    ];
    for (name, steps, what) in cases {
        let mut fixture = Fixture::new()?;
        fixture.contract.workflows.insert(
            name.to_owned(),
            Workflow {
                steps: steps.iter().map(|s| StepEntry::from(*s)).collect(),
            },
        );
        // Whatever the targets: a contract error stops every plan.
        let errors = fixture.errors(&["build"])?;
        let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
        assert_eq!(codes, ["CBK-0539"], "{}", rendered(&errors));
        assert!(rendered(&errors).contains(what), "{}", rendered(&errors));
    }
    Ok(())
}

// ------------------------------------------------- MIS-0035 K4: the lines of the steps

/// The lines of the origins of `errors`, in order.
fn lines(errors: &[codebase_plan::Error]) -> Vec<u32> {
    errors
        .iter()
        .map(|e| e.origin.as_ref().map_or(0, |o| o.line))
        .collect()
}

/// Each error at the line that follows the line of the one before, from `first`; on a
/// failure, the count of the errors elsewhere and the first of them, not the whole list.
fn assert_consecutive(errors: &[codebase_plan::Error], first: u32) {
    let got = lines(errors);
    let wrong: Vec<(usize, u32)> = got
        .iter()
        .enumerate()
        .filter(|(i, line)| u32::try_from(*i).ok().is_none_or(|i| **line != first + i))
        .map(|(i, line)| (i, *line))
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} errors are not at their own line; the first (index, line): {:?}",
        wrong.len(),
        got.len(),
        wrong.iter().take(3).collect::<Vec<_>>()
    );
}

/// A step written twice that selects nothing: each error points at its own entry, not both at
/// the first (before MIS-0035, the two errors named the same line).
#[test]
fn a_duplicated_failing_step_points_at_its_own_line() -> Test {
    let base = fs::read_to_string(fixture_dir().join("codebase.toml"))?;
    let first = u32::try_from(base.lines().count())? + 4;
    let fixture =
        Fixture::with_more("\n[workflows.bad]\nsteps = [\n  \"nothing\",\n  \"nothing\",\n]\n")?;
    let errors = fixture.errors(&["bad"])?;
    let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
    assert_eq!(codes, ["CBK-0522", "CBK-0522"], "{}", rendered(&errors));
    let text = rendered(&errors);
    assert!(
        text.contains("workflow `bad`, step 1 (`nothing`)"),
        "{text}"
    );
    assert!(
        text.contains("workflow `bad`, step 2 (`nothing`)"),
        "{text}"
    );
    assert_eq!(lines(&errors), [first, first + 1], "{text}");
    Ok(())
}

/// The layer `path:layer` and the repository's own contract, each valid alone, merged: the
/// layer's `ci` holds `layer_steps`, the repository's `all` is a workflow.
fn merged(layer_steps: &str) -> Result<(String, String, Contract), Box<dyn Error>> {
    let layer = format!("schema = 1\n\n[workflows.ci]\nsteps = [\n{layer_steps}]\n");
    let own = "schema = 1\n\n[workflows.all]\nsteps = [\"lint\"]\n".to_owned();
    let mut contract = parse(&layer).map_err(|d| format!("{d:?}"))?;
    let repository = parse(&own).map_err(|d| format!("{d:?}"))?;
    contract.workflows.extend(repository.workflows);
    Ok((layer, own, contract))
}

fn merged_errors(layer: &str, own: &str, contract: &Contract) -> Vec<codebase_plan::Error> {
    let sources = [
        Source {
            layer: Some("path:layer"),
            file: "rules/flow/rule.toml",
            text: layer,
        },
        Source {
            layer: None,
            file: "codebase.toml",
            text: own,
        },
    ];
    codebase_plan::workflow_errors(contract, &sources)
}

/// The same for a workflow problem of the merged contract (CBK-0539): a step of a layer
/// written twice that names a workflow of the repository.
#[test]
fn a_duplicated_step_of_the_merged_contract_points_at_its_own_line() -> Test {
    let (layer, own, contract) = merged("  \"all\",\n  \"all\",\n")?;
    let errors = merged_errors(&layer, &own, &contract);
    let text = rendered(&errors);
    let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
    assert_eq!(codes, ["CBK-0539", "CBK-0539"], "{text}");
    assert!(
        text.contains(
            "error[CBK-0539]: workflow `ci`, step 1 (`all`) names a workflow\n  --> rules/flow/rule.toml:5 (layer path:layer)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "error[CBK-0539]: workflow `ci`, step 2 (`all`) names a workflow\n  --> rules/flow/rule.toml:6 (layer path:layer)\n"
        ),
        "{text}"
    );
    // A valid merged contract has no workflow error.
    let (layer, own, contract) = merged("  \"lint\",\n")?;
    assert!(merged_errors(&layer, &own, &contract).is_empty());
    Ok(())
}

/// MIS-0036 L2: a step written twice in a layer and again in a later layer. The merge keeps
/// the first layer's list as it is and adds only the later layer's steps it does not hold yet,
/// so with layer one `ci = ["all", "all"]` and layer two `ci = ["x", "all"]` the merged steps
/// are `["all", "all", "x"]`: both `all` come from layer one, each at its own line. Before
/// MIS-0036, step 1 pointed at the `all` of layer two.
#[test]
fn a_step_repeated_in_a_layer_and_in_a_later_layer_points_at_the_entry_it_comes_from() -> Test {
    let one = "schema = 1\n\n[workflows.ci]\nsteps = [\n  \"all\",\n  \"all\",\n]\n";
    let own = "schema = 1\n\n[workflows.all]\nsteps = [\"lint\"]\n";
    let errors = |two: &str| -> Result<Vec<codebase_plan::Error>, Box<dyn Error>> {
        let mut contract = Contract::default();
        for text in [one, two, own] {
            let fragment = parse(text).map_err(|d| format!("{d:?}"))?;
            contract = codebase_model::contract::merge(&contract, &fragment)
                .map_err(|d| format!("{d:?}"))?;
        }
        let sources = [
            Source {
                layer: Some("path:one"),
                file: "rules/one/rule.toml",
                text: one,
            },
            Source {
                layer: Some("path:two"),
                file: "rules/two/rule.toml",
                text: two,
            },
            Source {
                layer: None,
                file: "codebase.toml",
                text: own,
            },
        ];
        Ok(codebase_plan::workflow_errors(&contract, &sources))
    };

    let two = "schema = 1\n\n[workflows.ci]\nsteps = [\n  \"x\",\n  \"all\",\n]\n";
    let found = errors(two)?;
    let text = rendered(&found);
    let codes: Vec<&str> = found.iter().map(|e| e.code).collect();
    assert_eq!(codes, ["CBK-0539", "CBK-0539"], "{text}");
    assert!(
        text.contains(
            "error[CBK-0539]: workflow `ci`, step 1 (`all`) names a workflow\n  --> rules/one/rule.toml:5 (layer path:one)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "error[CBK-0539]: workflow `ci`, step 2 (`all`) names a workflow\n  --> rules/one/rule.toml:6 (layer path:one)\n"
        ),
        "{text}"
    );

    // A later layer that removes the step and adds it again: the one merged step is the later
    // layer's.
    let two = "schema = 1\n\n[workflows.ci]\nsteps = [\n  \"!all\",\n  \"all\",\n]\n";
    let found = errors(two)?;
    let text = rendered(&found);
    assert_eq!(found.len(), 1, "{text}");
    assert!(
        text.contains(
            "error[CBK-0539]: workflow `ci`, step 1 (`all`) names a workflow\n  --> rules/two/rule.toml:6 (layer path:two)\n"
        ),
        "{text}"
    );
    Ok(())
}

/// The steps of a workflow that fail, in their thousands, are each found at their line in a
/// time linear in their number, and every error is kept (no cap). The bound is generous: a
/// quadratic search took seconds here before MIS-0035 in a debug build.
#[test]
fn ten_thousand_failing_steps_finish_quickly_each_at_its_line() -> Test {
    const STEPS: usize = 10_000;
    let started = std::time::Instant::now();

    // Steps that select nothing, planned.
    let base = fs::read_to_string(fixture_dir().join("codebase.toml"))?;
    let first = u32::try_from(base.lines().count())? + 4;
    let steps: String = (0..STEPS).map(|i| format!("  \"nothing{i}\",\n")).collect();
    let fixture = Fixture::with_more(&format!("\n[workflows.bad]\nsteps = [\n{steps}]\n"))?;
    let errors = fixture.errors(&["bad"])?;
    assert_eq!(errors.len(), STEPS);
    assert_consecutive(&errors, first);

    // Steps that name a workflow, in the merged contract.
    let steps: String = (0..STEPS).map(|_| "  \"all\",\n").collect();
    let (layer, own, contract) = merged(&steps)?;
    let errors = merged_errors(&layer, &own, &contract);
    assert_eq!(errors.len(), STEPS);
    assert_consecutive(&errors, 5);

    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(60),
        "{STEPS} failing steps took {elapsed:?}"
    );
    Ok(())
}
