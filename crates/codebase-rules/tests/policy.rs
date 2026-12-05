//! Severities, waivers, locked rules and scopes at the level of the engine (the end-to-end
//! checks are in crates/codebase/tests/check_cli.rs).

use std::error::Error;

use codebase_model::contract::{Date, Severity, parse};
use codebase_model::{Finding, MemorySource, Notice, Project, SCHEMA, Workspace};
use codebase_rules::{Evaluation, Failure, Input, evaluate};

type Test = Result<(), Box<dyn Error>>;

fn project(id: &str) -> Project {
    Project {
        id: id.to_owned(),
        aliases: vec![format!("npm:{id}")],
        kind: Some("app".to_owned()),
        tags: Vec::new(),
        languages: Vec::new(),
        manifests: Vec::new(),
        members: Vec::new(),
    }
}

fn run(
    contract: &str,
    now: (i32, u8, u8),
    staged: Option<&[String]>,
    notices: Vec<Notice>,
) -> Result<Result<Evaluation, Failure>, Box<dyn Error>> {
    let contract = parse(contract).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: vec![project("apps/a"), project("apps/b")],
        edges: Vec::new(),
        notices,
    };
    let source = MemorySource::new().with("apps/a/x", "");
    let input = Input {
        contract: &contract,
        contract_text: None,
        workspace: &workspace,
        source: &source,
        now: Date::new(now.0, now.1, now.2).ok_or("date")?,
        staged,
        commit_message: None,
        capabilities: &[],
    };
    Ok(evaluate(&input))
}

const RULE: &str = "schema = 1\n[[rule]]\nid = \"readme\"\nrequires = [\"README.md\"]\n";

fn waiver(project: &str, expires: &str) -> String {
    format!(
        "{RULE}[[waiver]]\nrule = \"readme\"\nproject = \"{project}\"\nowner = \"@bob\"\nexpires = \"{expires}\"\n"
    )
}

fn rules(findings: &[Finding]) -> Vec<(&str, Option<&str>)> {
    findings
        .iter()
        .map(|f| (f.rule.as_str(), f.project.as_deref()))
        .collect()
}

#[test]
fn a_waiver_matches_a_project_by_path_glob_or_alias() -> Test {
    for selector in ["apps/a", "apps/*", "npm:apps/a"] {
        let found = run(
            &waiver(selector, "2027-01-01"),
            (2026, 11, 23),
            None,
            vec![],
        )??;
        let hidden = found
            .waived
            .iter()
            .filter(|f| f.project.as_deref() == Some("apps/a"))
            .count();
        assert_eq!(hidden, 1, "{selector}");
        assert!(
            found
                .findings
                .iter()
                .all(|f| f.project.as_deref() != Some("apps/a")),
            "{selector}: {:?}",
            found.findings
        );
    }
    Ok(())
}

#[test]
fn a_waiver_expires_the_day_after_its_date() -> Test {
    let contract = waiver("apps/a", "2026-11-23");
    let on = run(&contract, (2026, 11, 23), None, vec![])??;
    assert!(on.findings.iter().all(|f| f.rule != "waiver-expired"));
    let after = run(&contract, (2026, 11, 24), None, vec![])??;
    assert!(after.findings.iter().any(|f| f.rule == "waiver-expired"));
    assert_eq!(
        rules(&after.findings)
            .iter()
            .filter(|(rule, _)| *rule == "readme")
            .count(),
        2,
        "both projects violate again"
    );
    Ok(())
}

#[test]
fn a_locked_rule_keeps_its_findings_and_reports_the_waiver() -> Test {
    let contract =
        waiver("apps/a", "2027-01-01").replace("id = \"readme\"", "id = \"readme\"\nlocked = true");
    let found = run(&contract, (2026, 11, 23), None, vec![])??;
    assert!(found.waived.is_empty());
    assert!(
        found
            .findings
            .iter()
            .any(|f| f.rule == "waiver-locked" && f.severity == Severity::Error)
    );
    assert_eq!(
        found.findings.iter().filter(|f| f.rule == "readme").count(),
        2
    );
    Ok(())
}

#[test]
fn a_waiver_of_an_unknown_rule_is_an_unused_info() -> Test {
    let contract =
        format!("{RULE}[[waiver]]\nrule = \"nope\"\nowner = \"@bob\"\nexpires = \"2027-01-01\"\n");
    let found = run(&contract, (2026, 11, 23), None, vec![])??;
    let unused = found
        .findings
        .iter()
        .find(|f| f.rule == "waiver-unused")
        .ok_or("unused")?;
    assert_eq!(unused.severity, Severity::Info);
    assert!(unused.message.contains("no rule"), "{}", unused.message);
    Ok(())
}

#[test]
fn a_wrong_selector_is_a_contract_failure_with_the_place() -> Test {
    let contract = "schema = 1\n[[rule]]\nid = \"x\"\nfor = \"(kind:app\"\nrequires = [\"a\"]\n";
    let parsed = parse(contract).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: vec![],
        edges: vec![],
        notices: vec![],
    };
    let source = MemorySource::new();
    let input = Input {
        contract: &parsed,
        contract_text: Some(contract),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 11, 23).ok_or("date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    let Err(Failure::Contract(diagnostics)) = evaluate(&input) else {
        return Err("a contract failure".into());
    };
    let first = diagnostics.first().ok_or("a diagnostic")?;
    assert_eq!(first.code, "CBK-0300");
    assert_eq!(first.location.map(|l| l.line), Some(4));
    Ok(())
}

#[test]
fn staged_files_narrow_the_projects_and_the_pathless_findings() -> Test {
    let staged = vec!["apps/a/x".to_owned()];
    let found = run(RULE, (2026, 11, 23), Some(&staged), vec![])??;
    assert_eq!(rules(&found.findings), [("readme", Some("apps/a"))]);
    let nothing = run(RULE, (2026, 11, 23), Some(&[]), vec![])??;
    assert!(nothing.findings.is_empty());
    Ok(())
}

#[test]
fn the_notices_of_the_model_are_findings_with_their_severity() -> Test {
    let notice = Notice {
        severity: Severity::Warning,
        code: "CBK-0202".to_owned(),
        project: "apps/b".to_owned(),
        message: "`apps/b` has a recognised manifest but matches no kind".to_owned(),
    };
    let found = run("schema = 1\n", (2026, 11, 23), None, vec![notice])??;
    let [finding] = found.findings.as_slice() else {
        return Err(format!("{:?}", found.findings).into());
    };
    assert_eq!(finding.rule, "unclassified");
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.project.as_deref(), Some("apps/b"));
    Ok(())
}

#[test]
fn extends_is_reported_as_not_resolved() -> Test {
    let found = run(
        "schema = 1\nextends = [\"path:../layer\"]\n",
        (2026, 11, 23),
        None,
        vec![],
    )??;
    let [finding] = found.findings.as_slice() else {
        return Err(format!("{:?}", found.findings).into());
    };
    assert_eq!(finding.rule, "extends");
    assert_eq!(finding.severity, Severity::Info);
    Ok(())
}
