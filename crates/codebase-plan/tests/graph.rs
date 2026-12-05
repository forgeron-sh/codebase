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

// ------------------------------------------------- MIS-0120: long-running tasks

/// The errors of `resolve` over the projects of the `errors` fixture (`packages/a`,
/// `packages/b`) for the contract `tasks`: every task of the plan is checked, not only the
/// selected ones.
fn long_running(tasks: &str) -> Result<Vec<codebase_plan::Error>, Box<dyn Error>> {
    let fixture = Fixture::with_text("errors", &format!("schema = 1\n\n{tasks}"))?;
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
    Ok(resolve(&repository).err().unwrap_or_default())
}

fn a_task(name: &str, body: &str) -> String {
    format!("[project.\"packages/a\".tasks.{name}]\nrun = \"x\"\n{body}\n")
}

#[test]
fn a_ready_when_on_a_task_that_is_not_persistent_is_refused() -> Test {
    for (body, line) in [
        ("ready_when = { port = 3000 }", 5),
        ("persistent = false\nready_when = { port = 3000 }", 6),
    ] {
        let errors = long_running(&a_task("dev", body))?;
        assert_eq!(
            codes_of(&errors),
            [codes::READY_WHEN_NOT_PERSISTENT],
            "{}",
            rendered(&errors)
        );
        let error = errors.first().ok_or("no error")?;
        assert!(error.what.contains("`packages/a#dev`"), "{}", error.what);
        assert!(error.fix.contains("persistent = true"), "{}", error.fix);
        assert_eq!(
            error.origin.as_ref().map(ToString::to_string).as_deref(),
            Some(format!("codebase.toml:{line}").as_str())
        );
    }
    let valid = long_running(&a_task(
        "dev",
        "persistent = true\nready_when = { port = 3000 }",
    ))?;
    assert!(valid.is_empty(), "{}", rendered(&valid));
    Ok(())
}

/// The contract crate refuses a bad table when it reads the text; the plan checks the tasks
/// it is given, so a contract built by hand (or merged from layers) is checked too.
#[test]
fn a_ready_when_with_no_probe_or_a_value_out_of_range_is_refused_by_the_plan() -> Test {
    use codebase_model::contract::ReadyWhen;
    let text = format!(
        "schema = 1\n\n{}",
        a_task("dev", "persistent = true\nready_when = { port = 3000 }")
    );
    let valid = Fixture::with_text("errors", &text)?;
    for (ready, needle) in [
        (
            ReadyWhen {
                timeout: Some("5s".to_owned()),
                ..ReadyWhen::default()
            },
            "none of `port`",
        ),
        (
            ReadyWhen {
                port: Some(0),
                ..ReadyWhen::default()
            },
            "1 to 65535",
        ),
        (
            ReadyWhen {
                port: Some(70_000),
                ..ReadyWhen::default()
            },
            "1 to 65535",
        ),
        (
            ReadyWhen {
                log: Some(String::new()),
                ..ReadyWhen::default()
            },
            "empty",
        ),
        (
            ReadyWhen {
                http: Some("https://localhost".to_owned()),
                port: Some(1),
                ..ReadyWhen::default()
            },
            "http://",
        ),
        (
            ReadyWhen {
                port: Some(1),
                timeout: Some("2h".to_owned()),
                ..ReadyWhen::default()
            },
            "`1h`",
        ),
    ] {
        let mut contract = valid.contract.clone();
        let task = contract
            .project
            .get_mut("packages/a")
            .and_then(|p| p.tasks.get_mut("dev"))
            .ok_or("no task")?;
        task.ready_when = Some(ready);
        let sources = [Source {
            layer: None,
            file: "codebase.toml",
            text: &text,
        }];
        let repository = Repository {
            contract: &contract,
            sources: &sources,
            workspace: &valid.workspace,
            engines: &[],
        };
        let errors = resolve(&repository).err().unwrap_or_default();
        assert_eq!(
            codes_of(&errors),
            [codes::READY_WHEN_INVALID],
            "{needle}: {}",
            rendered(&errors)
        );
        let error = errors.first().ok_or("no error")?;
        assert!(error.what.contains(needle), "{needle}: {}", error.what);
        assert!(error.what.contains("`packages/a#dev`"), "{}", error.what);
    }
    Ok(())
}

#[test]
fn a_task_that_needs_a_persistent_task_with_no_ready_when_is_refused() -> Test {
    let bare = format!(
        "{}{}",
        a_task("dev", "persistent = true"),
        "[project.\"packages/b\".tasks.web]\nrun = \"y\"\nneeds = [\"packages/a#dev\"]\n"
    );
    let errors = long_running(&bare)?;
    assert_eq!(
        codes_of(&errors),
        [codes::NEEDS_PERSISTENT_WITHOUT_READY],
        "{}",
        rendered(&errors)
    );
    let error = errors.first().ok_or("no error")?;
    assert!(
        error.what.contains("`packages/b#web`") && error.what.contains("`packages/a#dev`"),
        "{}",
        error.what
    );
    assert!(error.fix.contains("ready_when"), "{}", error.fix);
    // Through a selector, after it is resolved.
    let selector = bare.replace("packages/a#dev", "path:packages/a#dev");
    let errors = long_running(&selector)?;
    assert_eq!(
        codes_of(&errors),
        [codes::NEEDS_PERSISTENT_WITHOUT_READY],
        "{}",
        rendered(&errors)
    );
    // The same task with a `ready_when`, and a persistent task nobody needs, are valid.
    let ready = bare.replace(
        "persistent = true",
        "persistent = true\nready_when = { log = \"up\" }",
    );
    assert!(long_running(&ready)?.is_empty());
    assert!(long_running(&a_task("dev", "persistent = true"))?.is_empty());
    Ok(())
}

#[test]
fn a_persistent_task_with_retries_or_a_timeout_is_refused() -> Test {
    for (body, named) in [
        ("retries = 1", vec!["retries"]),
        ("timeout = \"1m\"", vec!["timeout"]),
        ("retries = 2\ntimeout = \"1m\"", vec!["retries", "timeout"]),
    ] {
        let errors = long_running(&a_task(
            "dev",
            &format!("persistent = true\nready_when = {{ port = 3000 }}\n{body}"),
        ))?;
        assert_eq!(
            codes_of(&errors),
            [codes::PERSISTENT_WITH_RETRIES_OR_TIMEOUT],
            "{}",
            rendered(&errors)
        );
        let error = errors.first().ok_or("no error")?;
        assert!(error.what.contains("`packages/a#dev`"), "{}", error.what);
        for key in named {
            assert!(error.what.contains(&format!("`{key}`")), "{}", error.what);
        }
        assert!(error.fix.contains("ready_when.timeout"), "{}", error.fix);
    }
    // `retries` and `timeout` stay fine on a task that is not persistent.
    assert!(long_running(&a_task("dev", "retries = 1\ntimeout = \"1m\""))?.is_empty());
    Ok(())
}

#[test]
fn an_interactive_task_that_needs_a_persistent_one_is_refused_directly_or_not() -> Test {
    let service = a_task("svc", "persistent = true\nready_when = { port = 3000 }");
    let direct = format!(
        "{service}[project.\"packages/b\".tasks.shell]\nrun = \"sh\"\ninteractive = true\nneeds = [\"packages/a#svc\"]\n"
    );
    let errors = long_running(&direct)?;
    assert_eq!(
        codes_of(&errors),
        [codes::INTERACTIVE_NEEDS_PERSISTENT],
        "{}",
        rendered(&errors)
    );
    let error = errors.first().ok_or("no error")?;
    assert!(
        error.what.contains("`packages/b#shell`") && error.what.contains("`packages/a#svc`"),
        "{}",
        error.what
    );
    // Not direct: shell needs up, up needs svc.
    let indirect = format!(
        "{service}{}[project.\"packages/b\".tasks.shell]\nrun = \"sh\"\ninteractive = true\nneeds = [\"packages/a#up\"]\n",
        "[project.\"packages/a\".tasks.up]\nrun = \"u\"\nneeds = [\"svc\"]\n"
    );
    let errors = long_running(&indirect)?;
    assert_eq!(
        codes_of(&errors),
        [codes::INTERACTIVE_NEEDS_PERSISTENT],
        "{}",
        rendered(&errors)
    );
    // An interactive task that needs an ordinary task, and an interactive persistent task, pass.
    let valid = format!(
        "{}[project.\"packages/b\".tasks.shell]\nrun = \"sh\"\ninteractive = true\nneeds = [\"packages/a#build\"]\n",
        a_task("build", "")
    );
    assert!(long_running(&valid)?.is_empty());
    let both = a_task(
        "dev",
        "persistent = true\ninteractive = true\nready_when = { port = 3000 }",
    );
    assert!(long_running(&both)?.is_empty());
    Ok(())
}

/// The checks look at every task of the plan: a plan of a target that selects none of the
/// faulty tasks still refuses them.
#[test]
fn the_long_running_checks_cover_tasks_the_target_does_not_select() -> Test {
    let text = format!(
        "{}{}",
        a_task("dev", "ready_when = { port = 3000 }"),
        a_task("other", "")
    );
    let fixture = Fixture::with_text("errors", &format!("schema = 1\n\n{text}"))?;
    let errors = fixture.errors(&["other"])?;
    assert_eq!(
        codes_of(&errors),
        [codes::READY_WHEN_NOT_PERSISTENT],
        "{}",
        rendered(&errors)
    );
    Ok(())
}
