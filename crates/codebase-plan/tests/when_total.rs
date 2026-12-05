//! MIS-0060 J2: the `when` of one plan are bounded in total. A step whose `when` cannot be
//! evaluated gives one error, not one per instance: its other instances are not evaluated
//! (NB-0101 N2, 256 instances of 2 s each were 8.5 minutes). All the `when` evaluations of a
//! plan share a total deadline, past which the plan stops with `CBK-0364` and the step it was
//! evaluating.

use std::error::Error;

use codebase_ecosystems::build_workspace;
use codebase_model::MemorySource;
use codebase_model::contract::parse;
use codebase_plan::{Plan, Repository, Source, WhenValues, plan_with};

type Test = Result<(), Box<dyn Error>>;

fn source() -> MemorySource {
    let mut source = MemorySource::new();
    source.insert(
        "package.json".to_owned(),
        b"{\"name\":\"gen\",\"private\":true,\"workspaces\":[\"a\",\"b\"]}".to_vec(),
    );
    for project in ["a", "b"] {
        source.insert(
            format!("{project}/package.json"),
            format!("{{\"name\":\"{project}\",\"version\":\"1.0.0\"}}").into_bytes(),
        );
    }
    source
}

const HEAD: &str = "schema = 1\n\n[kinds.crate]\npaths = [\"a\", \"b\"]\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

/// 64 values of `n` and 4 of `m`: 256 instances.
fn wide(id: &str, when: &str) -> String {
    let n: Vec<String> = (0..64).map(|v| format!("\"v{v}\"")).collect();
    format!(
        "  {{ id = \"{id}\", targets = [\"test\"], matrix = {{ n = [{}], m = [\"w\", \"x\", \"y\", \"z\"] }}, when = \"{when}\" }},\n",
        n.join(", ")
    )
}

type Planned = Result<Result<Plan, Vec<codebase_plan::Error>>, Box<dyn Error>>;

pub(crate) fn with_repository(
    steps: &str,
    run: &dyn Fn(&Repository<'_>) -> Result<Plan, Vec<codebase_plan::Error>>,
) -> Planned {
    let text = format!("{HEAD}[workflows.ci]\nsteps = [\n{steps}]\n");
    let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
    let memory = source();
    let workspace =
        build_workspace(&contract, Some(&text), &memory).map_err(|d| format!("{d:?}"))?;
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
    Ok(run(&repository))
}

#[test]
fn a_step_of_256_instances_whose_when_fails_gives_one_error() -> Test {
    // A string and an int: an error of evaluation for every instance.
    let steps = format!(
        "{}{}",
        wide("first", "matrix.n + 1 == 2"),
        wide("second", "matrix.m + 1 == 2")
    );
    let Err(errors) = with_repository(&steps, &|repository| {
        plan_with(repository, &["ci"], &WhenValues::default())
    })?
    else {
        panic!("planned");
    };
    let of_when: Vec<&codebase_plan::Error> = errors
        .iter()
        .filter(|e| codebase_rules::codes::WHEN.contains(&e.code))
        .collect();
    assert_eq!(of_when.len(), 2, "one error per step: {of_when:#?}");
    assert!(of_when.iter().any(|e| e.what.contains("(`first`)")));
    assert!(of_when.iter().any(|e| e.what.contains("(`second`)")));
    Ok(())
}

#[test]
fn past_the_total_deadline_the_plan_stops_with_cbk_0364_and_the_step() -> Test {
    let steps = "  { id = \"first\", targets = [\"test\"], when = \"true\" },\n  { id = \"second\", targets = [\"test\"], when = \"true\" },\n";
    let Err(errors) = with_repository(steps, &|repository| {
        codebase_plan::plan_with_deadline(
            repository,
            &["ci"],
            &WhenValues::default(),
            std::time::Duration::ZERO,
        )
    })?
    else {
        panic!("planned");
    };
    assert_eq!(errors.len(), 1, "the plan stops at the first: {errors:#?}");
    let error = errors.first().ok_or("one error")?;
    assert_eq!(error.code, "CBK-0364");
    assert!(error.what.contains("(`first`)"), "{}", error.what);
    assert!(error.what.contains("total deadline"), "{}", error.what);
    // The default is the constant `docs/plan.md` names.
    assert_eq!(
        codebase_rules::when::PLAN_DEADLINE,
        std::time::Duration::from_secs(10)
    );
    Ok(())
}
