//! MIS-0099 K2: the built-in rule `capability-missing` over the lines `codebase capabilities`
//! prints (the end-to-end checks are in crates/codebase/tests/capability_missing_cli.rs).

use std::error::Error;

use codebase_model::contract::{
    CapabilityLine, Date, ProjectLine, Severity, Status, WaiverInfo, parse,
};
use codebase_model::{Finding, MemorySource, Project, SCHEMA, Workspace};
use codebase_rules::{Evaluation, Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

fn project(id: &str) -> Project {
    Project {
        id: id.to_owned(),
        aliases: vec![format!("npm:{id}")],
        kind: Some("lib".to_owned()),
        tags: Vec::new(),
        languages: Vec::new(),
        manifests: Vec::new(),
        members: Vec::new(),
    }
}

fn line(capability: &str, engine: Option<&str>, status: Status) -> CapabilityLine {
    CapabilityLine {
        capability: capability.to_owned(),
        engine: engine.map(str::to_owned),
        decided_by: engine.map(|_| "repository".to_owned()),
        layer: None,
        status,
        waiver: None,
        waiver_expired: None,
    }
}

fn of(project: &str, capabilities: Vec<CapabilityLine>) -> ProjectLine {
    ProjectLine {
        project: project.to_owned(),
        kind: Some("lib".to_owned()),
        capabilities,
    }
}

fn run(
    contract: &str,
    now: (i32, u8, u8),
    staged: Option<&[String]>,
    lines: &[ProjectLine],
) -> Result<Evaluation, Box<dyn Error>> {
    let contract = parse(contract).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: vec![project("packages/a"), project("packages/b")],
        edges: Vec::new(),
        notices: Vec::new(),
    };
    let source = MemorySource::new()
        .with("packages/a/x", "")
        .with("packages/b/x", "");
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: Date::new(now.0, now.1, now.2).ok_or("date")?,
        staged,
        commit_message: None,
        capabilities: lines,
    };
    Ok(evaluate(&input).map_err(|f| f.to_string())?)
}

const EMPTY: &str = "schema = 1\n";
const BEFORE: (i32, u8, u8) = (2027, 1, 10);

fn missing(evaluation: &Evaluation) -> Vec<&Finding> {
    evaluation
        .findings
        .iter()
        .filter(|f| f.rule == "capability-missing")
        .collect()
}

#[test]
fn no_engine_is_a_finding_with_the_project_the_code_and_a_fix() -> Test {
    let lines = [of(
        "packages/a",
        vec![line("format", None, Status::NoEngine)],
    )];
    let evaluation = run(EMPTY, BEFORE, None, &lines)?;
    let found = missing(&evaluation);
    assert_eq!(found.len(), 1, "{:?}", evaluation.findings);
    let finding = found[0];
    assert_eq!(finding.code, "CBK-0326");
    assert_eq!(finding.project.as_deref(), Some("packages/a"));
    assert!(finding.path.is_none());
    assert!(finding.message.contains("`format`"), "{}", finding.message);
    assert!(
        finding.message.contains("kind `lib`"),
        "{}",
        finding.message
    );
    assert!(finding.message.contains("no engine"), "{}", finding.message);
    assert!(
        finding.fix.contains("[capabilities.format] engine ="),
        "{}",
        finding.fix
    );
    assert!(
        finding.fix.contains("waive")
            && finding.fix.contains("expires")
            && finding.fix.contains("owner"),
        "{}",
        finding.fix
    );
    assert_eq!(evaluation.rules, 1);
    Ok(())
}

#[test]
fn an_engine_that_does_not_provide_it_names_the_engine() -> Test {
    let lines = [of(
        "packages/b",
        vec![line("lint", Some("fmt-a"), Status::EngineDoesNotProvide)],
    )];
    let evaluation = run(EMPTY, BEFORE, None, &lines)?;
    let found = missing(&evaluation);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("`fmt-a` does not provide it"),
        "{}",
        found[0].message
    );
    Ok(())
}

#[test]
fn an_engine_or_an_active_waiver_gives_no_finding_and_no_rule() -> Test {
    let mut waived = line("lint", Some("x"), Status::Waived);
    waived.waiver = Some(WaiverInfo {
        reason: "generated".to_owned(),
        expires: "2027-02-01".to_owned(),
        owner: "@bob".to_owned(),
    });
    let lines = [of(
        "packages/a",
        vec![line("format", Some("fmt-a"), Status::Ok), waived],
    )];
    let evaluation = run(EMPTY, BEFORE, None, &lines)?;
    assert!(missing(&evaluation).is_empty(), "{:?}", evaluation.findings);
    assert_eq!(evaluation.rules, 1, "a requirement existed, the rule ran");
    let evaluation = run(EMPTY, BEFORE, None, &[])?;
    assert_eq!(evaluation.rules, 0, "nothing required, no rule counted");
    let none = [of("packages/a", Vec::new())];
    assert_eq!(run(EMPTY, BEFORE, None, &none)?.rules, 0);
    Ok(())
}

#[test]
fn an_expired_waiver_excuses_nothing_and_its_date_is_named() -> Test {
    let mut expired = line("format", None, Status::NoEngine);
    expired.waiver_expired = Some("2027-02-01".to_owned());
    let lines = [of("packages/a", vec![expired])];
    let evaluation = run(EMPTY, BEFORE, None, &lines)?;
    let found = missing(&evaluation);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("its waiver ended on 2027-02-01"),
        "{}",
        found[0].message
    );
    Ok(())
}

#[test]
fn a_warning_before_2027_03_01_and_an_error_from_it() -> Test {
    let lines = [of(
        "packages/a",
        vec![line("format", None, Status::NoEngine)],
    )];
    let before = run(EMPTY, (2027, 2, 28), None, &lines)?;
    assert_eq!(missing(&before)[0].severity, Severity::Warning);
    assert!(
        missing(&before)[0].why.contains("2027-03-01"),
        "{}",
        missing(&before)[0].why
    );
    let from = run(EMPTY, (2027, 3, 1), None, &lines)?;
    assert_eq!(missing(&from)[0].severity, Severity::Error);
    // The policy does not change the date: the rule is dated like the base layer's.
    let policy = "schema = 1\n[policy]\nseverity_default = \"error\"\n";
    let early = run(policy, (2027, 1, 1), None, &lines)?;
    assert_eq!(missing(&early)[0].severity, Severity::Warning);
    Ok(())
}

#[test]
fn a_waiver_of_the_rule_removes_the_finding() -> Test {
    let lines = [
        of("packages/a", vec![line("format", None, Status::NoEngine)]),
        of("packages/b", vec![line("format", None, Status::NoEngine)]),
    ];
    let contract = "schema = 1\n[[waiver]]\nrule = \"capability-missing\"\nproject = \"packages/a\"\nowner = \"@bob\"\nexpires = \"2027-02-01\"\n";
    let evaluation = run(contract, BEFORE, None, &lines)?;
    let found = missing(&evaluation);
    assert_eq!(found.len(), 1, "{:?}", evaluation.findings);
    assert_eq!(found[0].project.as_deref(), Some("packages/b"));
    assert_eq!(evaluation.waived.len(), 1);
    Ok(())
}

#[test]
fn staged_files_keep_only_the_projects_they_belong_to() -> Test {
    let lines = [
        of("packages/a", vec![line("format", None, Status::NoEngine)]),
        of("packages/b", vec![line("format", None, Status::NoEngine)]),
    ];
    let staged = vec!["packages/a/x".to_owned()];
    let evaluation = run(EMPTY, BEFORE, Some(&staged), &lines)?;
    let found = missing(&evaluation);
    assert_eq!(found.len(), 1, "{:?}", evaluation.findings);
    assert_eq!(found[0].project.as_deref(), Some("packages/a"));
    Ok(())
}
