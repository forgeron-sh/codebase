//! MIS-0050 J2 for the plan crate: the steps of a workflow are nodes of the plan, with their
//! tasks and their `needs`, and no edge joins the tasks of two steps. A plan of 10 steps of 200
//! tasks each, each step needing the one before, is planned in time of the order of its tasks.

use std::error::Error;
use std::time::Instant;

use codebase_ecosystems::build_workspace;
use codebase_model::MemorySource;
use codebase_model::contract::parse;
use codebase_plan::{Repository, Source, plan};

type Test = Result<(), Box<dyn Error>>;

const PROJECTS: usize = 200;
const STEPS: usize = 10;

/// A repository of `PROJECTS` projects, each with the tasks `t0` to `t9`, and a workflow of
/// `STEPS` steps: step `i` has the task `t{i}` of every project, and needs step `i - 1`.
fn generated() -> Result<(String, MemorySource), Box<dyn Error>> {
    let mut source = MemorySource::new();
    let members: Vec<String> = (0..PROJECTS).map(|i| format!("\"p/{i}\"")).collect();
    source.insert(
        "package.json".to_owned(),
        format!(
            "{{\"name\":\"gen\",\"private\":true,\"workspaces\":[{}]}}",
            members.join(",")
        )
        .into_bytes(),
    );
    for i in 0..PROJECTS {
        source.insert(
            format!("p/{i}/package.json"),
            format!("{{\"name\":\"p{i}\",\"version\":\"1.0.0\"}}").into_bytes(),
        );
    }
    let mut text = String::from("schema = 1\n\n[kinds.package]\npaths = [\"p/*\"]\n\n");
    for step in 0..STEPS {
        text.push_str(&format!(
            "[tasks.t{step}]\nfor = \"*\"\nrun = \"t{step}\"\n\n"
        ));
    }
    text.push_str("[workflows.check]\nsteps = [\n");
    for step in 0..STEPS {
        let needs = if step == 0 {
            String::new()
        } else {
            format!(", needs = [\"s{}\"]", step - 1)
        };
        text.push_str(&format!(
            "  {{ id = \"s{step}\", targets = [\"t{step}\"]{needs} }},\n"
        ));
    }
    text.push_str("]\n");
    Ok((text, source))
}

#[test]
fn ten_steps_of_two_hundred_tasks_plan_without_an_edge_between_tasks() -> Test {
    let (text, source) = generated()?;
    let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
    let workspace =
        build_workspace(&contract, Some(&text), &source).map_err(|d| format!("{d:?}"))?;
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
    let started = Instant::now();
    let planned = plan(&repository, &["check"]).map_err(|e| format!("{e:?}"))?;
    let elapsed = started.elapsed();
    assert_eq!(planned.tasks.len(), PROJECTS * STEPS);
    assert_eq!(planned.steps.len(), STEPS);
    // The `needs` of steps are not edges between tasks: the tasks need nothing.
    assert!(planned.edges.is_empty(), "{} edges", planned.edges.len());
    assert!(planned.tasks.iter().all(|t| t.needs.is_empty()));
    for (index, step) in planned.steps.iter().enumerate() {
        assert_eq!(step.id, format!("s{index}"));
        assert_eq!(step.tasks.len(), PROJECTS);
        let needs: Vec<String> = if index == 0 {
            Vec::new()
        } else {
            vec![format!("s{}", index - 1)]
        };
        assert_eq!(step.needs, needs);
    }
    // 2 000 tasks and 10 steps: far below a second in a release build; the bound of a debug
    // build is a guard against a quadratic plan (2 000 x 2 000 edges would not fit it).
    let bound = if cfg!(debug_assertions) { 20 } else { 1 };
    assert!(
        elapsed.as_secs() < bound,
        "{elapsed:?} for {} tasks",
        PROJECTS * STEPS
    );
    Ok(())
}

/// A step that needs a step listed after it is planned after it: the steps of the plan come in
/// an order where each follows the steps it needs.
#[test]
fn the_steps_come_after_the_steps_they_need() -> Test {
    let text = "schema = 1\n\n[kinds.package]\npaths = [\"p/*\"]\n\n[tasks.a]\nfor = \"*\"\nrun = \"a\"\n\n[tasks.b]\nfor = \"*\"\nrun = \"b\"\n\n[workflows.w]\nsteps = [\n  { id = \"last\", targets = [], needs = [\"mid\"] },\n  { id = \"mid\", targets = [\"a\"], needs = [\"first\"] },\n  { id = \"first\", targets = [\"b\"] },\n]\n";
    let mut source = MemorySource::new();
    source.insert(
        "package.json".to_owned(),
        b"{\"name\":\"g\",\"private\":true,\"workspaces\":[\"p/0\"]}".to_vec(),
    );
    source.insert(
        "p/0/package.json".to_owned(),
        b"{\"name\":\"p0\",\"version\":\"1.0.0\"}".to_vec(),
    );
    let contract = parse(text).map_err(|d| format!("{d:?}"))?;
    let workspace =
        build_workspace(&contract, Some(text), &source).map_err(|d| format!("{d:?}"))?;
    let sources = [Source {
        layer: None,
        file: "codebase.toml",
        text,
    }];
    let repository = Repository {
        contract: &contract,
        sources: &sources,
        workspace: &workspace,
        engines: &[],
    };
    let planned = plan(&repository, &["w"]).map_err(|e| format!("{e:?}"))?;
    let ids: Vec<&str> = planned.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["first", "mid", "last"]);
    // The position is the one in the workflow.
    let positions: Vec<u32> = planned.steps.iter().map(|s| s.position).collect();
    assert_eq!(positions, [3, 2, 1]);
    assert!(planned.steps.last().is_some_and(|s| s.gate));
    assert_eq!(planned.tasks.len(), 2);
    Ok(())
}
