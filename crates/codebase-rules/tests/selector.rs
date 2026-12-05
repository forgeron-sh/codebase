//! Milestone J1 acceptance check (MIS-0028): no selector can overflow the stack.
//!
//! A selector nested deeper than 64 levels of `!` and `(` is a `SelectorError` that names
//! the limit and the character where the limit is passed; one at exactly the limit parses
//! and matches as before. Before MIS-0028 the parser recursed once per level and 50 000
//! levels aborted the process.

use std::error::Error;

use codebase_model::contract::{Date, parse};
use codebase_model::{MemorySource, Project, SCHEMA, Workspace};
use codebase_rules::{Failure, Input, Selector, evaluate};

type Test = Result<(), Box<dyn Error>>;

const LIMIT: usize = 64;

fn app() -> Project {
    Project {
        id: "apps/web".to_owned(),
        aliases: Vec::new(),
        kind: Some("app".to_owned()),
        tags: Vec::new(),
        languages: Vec::new(),
        manifests: Vec::new(),
        members: Vec::new(),
    }
}

fn nots(levels: usize) -> String {
    format!("{}kind:app", "!".repeat(levels))
}

fn parens(levels: usize) -> String {
    format!("{}kind:app{}", "(".repeat(levels), ")".repeat(levels))
}

/// `!(` repeated: two levels per pair.
fn mixed(pairs: usize) -> String {
    format!("{}kind:app{}", "!(".repeat(pairs), ")".repeat(pairs))
}

fn too_deep(text: &str, at: usize) -> Test {
    let Err(error) = Selector::parse(text) else {
        return Err(format!("a selector of {} characters parsed", text.len()).into());
    };
    assert_eq!(
        error.to_string(),
        format!(
            "the selector is nested deeper than the limit of {LIMIT} levels of `!` and `(`: \
             the level at character {at} is one too many"
        )
    );
    Ok(())
}

#[test]
fn fifty_thousand_negations_are_an_error_not_an_abort() -> Test {
    too_deep(&nots(50_000), LIMIT + 1)
}

#[test]
fn fifty_thousand_open_parentheses_are_an_error_not_an_abort() -> Test {
    too_deep(&"(".repeat(50_000), LIMIT + 1)?;
    too_deep(&parens(50_000), LIMIT + 1)
}

#[test]
fn a_selector_at_the_limit_parses_and_matches_as_before() -> Test {
    let web = app();
    // An even number of negations selects what the term selects.
    assert!(Selector::parse(&nots(LIMIT))?.matches(&web));
    assert!(!Selector::parse(&nots(LIMIT - 1))?.matches(&web));
    assert!(Selector::parse(&parens(LIMIT))?.matches(&web));
    assert!(Selector::parse(&mixed(LIMIT / 2))?.matches(&web));
    // Levels count only while they are open: siblings do not add up.
    let siblings = vec![parens(LIMIT); 100].join(" & ");
    assert!(Selector::parse(&siblings)?.matches(&web));
    Ok(())
}

#[test]
fn one_level_over_the_limit_is_an_error_naming_the_limit_and_the_place() -> Test {
    too_deep(&nots(LIMIT + 1), LIMIT + 1)?;
    too_deep(&parens(LIMIT + 1), LIMIT + 1)?;
    // `!(` pairs: the 65th level is the `!` of the 33rd pair, at character 65.
    too_deep(&mixed(LIMIT / 2 + 1), LIMIT + 1)?;
    // The place counts characters, not bytes, and includes the text before.
    too_deep(&format!("kind:é | {}", nots(LIMIT + 1)), 9 + LIMIT + 1)?;
    Ok(())
}

/// A `[[rule]] for` too deep is the contract failure of any wrong selector: CBK-0300, with
/// the place of the selector.
#[test]
fn a_rule_selector_too_deep_is_a_contract_failure_with_the_place() -> Test {
    for selector in [nots(50_000), "(".repeat(50_000), nots(LIMIT + 1)] {
        let contract =
            format!("schema = 1\n[[rule]]\nid = \"x\"\nfor = \"{selector}\"\nrequires = [\"a\"]\n");
        let parsed = parse(&contract).map_err(|d| format!("{d:?}"))?;
        let workspace = Workspace {
            schema: SCHEMA.to_owned(),
            projects: vec![app()],
            edges: vec![],
            notices: vec![],
        };
        let source = MemorySource::new();
        let input = Input {
            contract: &parsed,
            contract_text: Some(&contract),
            workspace: &workspace,
            source: &source,
            now: Date::new(2026, 11, 29).ok_or("date")?,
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
        assert!(first.what.contains("limit of 64 levels"), "{}", first.what);
    }
    // At the limit the rule applies.
    let contract = format!(
        "schema = 1\n[[rule]]\nid = \"x\"\nfor = \"{}\"\nrequires = [\"a\"]\n",
        nots(LIMIT)
    );
    let parsed = parse(&contract).map_err(|d| format!("{d:?}"))?;
    let workspace = Workspace {
        schema: SCHEMA.to_owned(),
        projects: vec![app()],
        edges: vec![],
        notices: vec![],
    };
    let source = MemorySource::new();
    let input = Input {
        contract: &parsed,
        contract_text: Some(&contract),
        workspace: &workspace,
        source: &source,
        now: Date::new(2026, 11, 29).ok_or("date")?,
        staged: None,
        commit_message: None,
        capabilities: &[],
    };
    let Ok(evaluation) = evaluate(&input) else {
        return Err("the rule at the limit is valid".into());
    };
    assert_eq!(evaluation.findings.len(), 1, "{:?}", evaluation.findings);
    Ok(())
}
