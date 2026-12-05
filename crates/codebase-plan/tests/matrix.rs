//! MIS-0051 J2 and J3 for the plan crate: a step with a `matrix` is expanded into instances,
//! each `when` is evaluated once per instance from the values the caller gives, and the
//! literal axes make task instances (DEC-0058). The crate reads no environment, no `git` and no
//! clock: the same contract and the same values give the same plan.

use std::collections::BTreeSet;
use std::error::Error;
use std::time::Instant;

use codebase_ecosystems::build_workspace;
use codebase_model::MemorySource;
use codebase_model::contract::parse;
use codebase_plan::{Plan, Repository, SkipReason, Source, WhenValues, codes, plan, plan_with};

type Test = Result<(), Box<dyn Error>>;

fn source(projects: &[&str]) -> MemorySource {
    let mut source = MemorySource::new();
    let members: Vec<String> = projects.iter().map(|p| format!("\"{p}\"")).collect();
    source.insert(
        "package.json".to_owned(),
        format!(
            "{{\"name\":\"gen\",\"private\":true,\"workspaces\":[{}]}}",
            members.join(",")
        )
        .into_bytes(),
    );
    for project in projects {
        source.insert(
            format!("{project}/package.json"),
            format!("{{\"name\":\"{project}\",\"version\":\"1.0.0\"}}").into_bytes(),
        );
    }
    source
}

const HEAD: &str = "schema = 1\n\n[kinds.crate]\npaths = [\"a\", \"b\", \"c\"]\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n[tasks.gen]\nfor = \"*\"\nrun = \"gen\"\n\n";

fn values() -> WhenValues {
    WhenValues {
        platform_id: "linux-x64-gnu".to_owned(),
        platform_os: "linux".to_owned(),
        platform_arch: "x86_64".to_owned(),
        git_branch: "main".to_owned(),
        ..WhenValues::default()
    }
}

type Planned = Result<Result<Plan, Vec<codebase_plan::Error>>, Box<dyn Error>>;

fn planned(steps: &str, values: &WhenValues, targets: &[&str]) -> Planned {
    let text = format!("{HEAD}[workflows.ci]\nsteps = [\n{steps}\n]\n");
    planned_text(&text, values, targets)
}

fn planned_text(text: &str, values: &WhenValues, targets: &[&str]) -> Planned {
    let contract = parse(text).map_err(|d| format!("{d:?}"))?;
    let memory = source(&["a", "b", "c"]);
    let workspace =
        build_workspace(&contract, Some(text), &memory).map_err(|d| format!("{d:?}"))?;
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
    Ok(plan_with(&repository, targets, values))
}

fn ids(plan: &Plan) -> Vec<&str> {
    plan.tasks.iter().map(|t| t.id.as_str()).collect()
}

#[test]
fn a_project_axis_makes_one_instance_for_each_project() -> Test {
    let plan = planned(
        "{ id = \"unit\", targets = [\"test\"], matrix = { project = \"kind:crate\" } }",
        &values(),
        &["ci"],
    )?
    .map_err(|e| format!("{e:?}"))?;
    let steps: Vec<&str> = plan.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(steps, ["unit (a)", "unit (b)", "unit (c)"]);
    assert_eq!(ids(&plan), ["a#test", "b#test", "c#test"]);
    assert!(plan.tasks.iter().all(|t| t.matrix.is_empty()));
    Ok(())
}

#[test]
fn literal_axes_make_task_instances_and_a_shared_need_is_planned_once() -> Test {
    let text = HEAD.replace(
        "[tasks.test]\nfor = \"*\"\nrun = \"test\"\n",
        "[tasks.test]\nfor = \"*\"\nrun = \"test\"\nneeds = [\"gen\"]\n",
    );
    let text = format!(
        "{text}[workflows.ci]\nsteps = [{{ id = \"unit\", targets = [\"test\"], matrix = {{ project = \"a\", target = [\"x\", \"y\"], arch = [\"1\"] }} }}]\n"
    );
    let contract = parse(&text).map_err(|d| format!("{d:?}"))?;
    let memory = source(&["a", "b", "c"]);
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
    let plan = plan(&repository, &["ci"]).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        ids(&plan),
        [
            "a#gen",
            "a#test[arch=1,target=x]",
            "a#test[arch=1,target=y]"
        ]
    );
    let ids: BTreeSet<&str> = plan.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        BTreeSet::from(["unit (1, a, x)", "unit (1, a, y)"]),
        "axes in name order: arch, project, target"
    );
    let instance = plan
        .tasks
        .iter()
        .find(|t| t.id.ends_with("[arch=1,target=y]"))
        .ok_or("no instance")?;
    assert_eq!(instance.name, "test");
    assert_eq!(instance.needs, ["a#gen"]);
    assert_eq!(instance.matrix.get("target").map(String::as_str), Some("y"));
    Ok(())
}

#[test]
fn a_platform_that_is_not_the_runs_is_skipped_and_keeps_no_task() -> Test {
    let plan = planned(
        "{ id = \"b\", targets = [\"a#test\"], matrix = { platform = [\"linux-x64-gnu\", \"darwin-arm64\"] } }",
        &values(),
        &["ci"],
    )?
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.steps[0].reason, None);
    assert_eq!(plan.steps[0].tasks, ["a#test"]);
    assert_eq!(plan.steps[1].reason, Some(SkipReason::Platform));
    assert!(plan.steps[1].tasks.is_empty());
    Ok(())
}

#[test]
fn a_when_is_evaluated_for_each_instance_with_its_matrix() -> Test {
    let plan = planned(
        "{ id = \"u\", targets = [\"a#test\"], matrix = { os = [\"linux\", \"mac\"] }, when = \"matrix.os == platform.os && git.branch == 'main'\" }",
        &values(),
        &["ci"],
    )?
    .map_err(|e| format!("{e:?}"))?;
    let by_id = |id: &str| plan.steps.iter().find(|s| s.id == id);
    let linux = by_id("u (linux)").ok_or("no linux")?;
    assert_eq!(linux.when_value, Some(true));
    assert_eq!(linux.reason, None);
    let inputs = linux.when_inputs.as_ref().ok_or("no inputs")?;
    assert_eq!(inputs.git.get("branch").map(String::as_str), Some("main"));
    assert_eq!(inputs.platform.get("os").map(String::as_str), Some("linux"));
    let mac = by_id("u (mac)").ok_or("no mac")?;
    assert_eq!(mac.when_value, Some(false));
    assert_eq!(mac.reason, Some(SkipReason::When));
    assert!(mac.tasks.is_empty());
    Ok(())
}

#[test]
fn the_same_values_give_the_same_plan() -> Test {
    let steps = "{ id = \"u\", targets = [\"test\"], matrix = { project = \"kind:crate\", t = [\"x\", \"y\"] }, when = \"git.sha == '' || ci\" }";
    let first = planned(steps, &values(), &["ci"])?.map_err(|e| format!("{e:?}"))?;
    let second = planned(steps, &values(), &["ci"])?.map_err(|e| format!("{e:?}"))?;
    assert_eq!(first.to_json(), second.to_json());
    Ok(())
}

#[test]
fn a_product_over_256_is_refused_before_anything_is_expanded() -> Test {
    // 4 axes of 64 values: 16 777 216 combinations, which must never be built.
    let list: Vec<String> = (0..64).map(|i| format!("\"v{i}\"")).collect();
    let axes: Vec<String> = (0..4)
        .map(|i| format!("a{i} = [{}]", list.join(", ")))
        .collect();
    let steps = format!(
        "{{ id = \"u\", targets = [\"test\"], matrix = {{ {} }} }}",
        axes.join(", ")
    );
    let started = Instant::now();
    let errors = planned(&steps, &values(), &["ci"])?
        .err()
        .ok_or("planned")?;
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, codes::MATRIX_TOO_MANY);
    assert!(errors[0].what.contains("16777216"), "{}", errors[0].what);
    Ok(())
}

#[test]
fn a_selector_that_matches_nothing_is_a_plan_error() -> Test {
    let errors = planned(
        "{ id = \"u\", targets = [\"test\"], matrix = { project = \"kind:nothing\" } }",
        &values(),
        &["ci"],
    )?
    .err()
    .ok_or("planned")?;
    assert_eq!(errors[0].code, codes::MATRIX_NO_INSTANCE);
    assert!(!errors[0].is_contract());
    Ok(())
}

#[test]
fn a_when_that_cannot_be_evaluated_is_a_contract_error_naming_the_instance() -> Test {
    for (when, code) in [("'text'", "CBK-0363"), ("1 / 0 > 0", "CBK-0362")] {
        let errors = planned(
            &format!("{{ id = \"u\", targets = [\"test\"], when = \"{when}\" }}"),
            &values(),
            &["ci"],
        );
        let errors = errors?.err().ok_or("planned")?;
        assert_eq!(errors[0].code, code, "{when}");
        assert!(errors[0].is_contract(), "{when}");
        assert!(
            errors[0].what.contains("instance `u`"),
            "{}",
            errors[0].what
        );
    }
    Ok(())
}

#[test]
fn a_workflow_without_a_matrix_or_a_when_plans_as_it_did() -> Test {
    let plain = planned(
        "\"test\", { id = \"g\", targets = [], needs = [\"test\"] }",
        &values(),
        &["ci"],
    )?
    .map_err(|e| format!("{e:?}"))?;
    let json = plain.to_json();
    for key in ["\"matrix\"", "\"when\"", "\"when_value\"", "\"reason\""] {
        assert!(!json.contains(key), "{key}: {json}");
    }
    // The values are not read when there is nothing to evaluate.
    let other = planned(
        "\"test\", { id = \"g\", targets = [], needs = [\"test\"] }",
        &WhenValues::default(),
        &["ci"],
    )?
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(json, other.to_json());
    Ok(())
}

#[test]
fn a_name_of_env_is_declared_or_refused_and_a_declared_one_that_is_unset_is_absent() -> Test {
    let workflow = "[workflows.ci]\nsteps = [{ id = \"u\", targets = [\"test\"], when = \"env.X == 's3cr3t-value'\" }]\n";
    // Not declared: the plan refuses it too, with the code of the contract.
    let text = format!("{HEAD}{workflow}");
    let errors = planned_text(&text, &values(), &["ci"])?
        .err()
        .ok_or("planned")?;
    assert_eq!(errors[0].code, "CBK-0579");
    assert!(errors[0].is_contract());
    // Declared and set: read. Declared and not set: absent, an error of evaluation.
    let text = format!("{HEAD}[env]\npass = [\"X\"]\n\n{workflow}");
    let mut set = values();
    set.env.insert("X".to_owned(), "s3cr3t-value".to_owned());
    let plan = planned_text(&text, &set, &["ci"])?.map_err(|e| format!("{e:?}"))?;
    assert_eq!(plan.steps[0].when_value, Some(true));
    let inputs = plan.steps[0].when_inputs.as_ref().ok_or("no inputs")?;
    assert_eq!(inputs.env, ["X"], "the name, never the value");
    assert!(
        // Only the expression as written holds the text, which is not a value read from env.
        plan.to_json().matches("s3cr3t-value").count() == 1,
        "no value of env in the plan"
    );
    let errors = planned_text(&text, &values(), &["ci"])?
        .err()
        .ok_or("planned")?;
    assert_eq!(errors[0].code, "CBK-0362");
    Ok(())
}
