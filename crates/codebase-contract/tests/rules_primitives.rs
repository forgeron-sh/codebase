//! Milestone J1 acceptance check (MIS-0091): the level-1 primitives `max_size` and
//! `forbids_content` parse, are validated, and are in the committed JSON Schema.
//!
//! A pattern that does not compile is not a mistake of this crate (it holds no regular
//! expression engine): `codebase-rules` reports it as CBK-0301 before any file is read, and
//! `crates/codebase-rules/tests/content_rules.rs` checks that.

use std::error::Error;

use codebase_contract::{Contract, Diagnostic, codes, json_schema, parse};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn contract(text: &str) -> Result<Contract, Box<dyn Error>> {
    parse(text).map_err(|d| format!("{d:?}").into())
}

fn refused(text: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    match parse(text) {
        Ok(_) => Err("the contract was accepted".into()),
        Err(diagnostics) => Ok(diagnostics),
    }
}

/// The rule at `index`, as JSON, so that the test reads what the parser kept.
fn rule(parsed: &Contract, index: usize) -> Result<Value, Box<dyn Error>> {
    let rule = parsed.rule.get(index).ok_or("no such rule")?;
    Ok(serde_json::to_value(rule)?)
}

#[test]
fn max_size_parses_with_and_without_paths() -> Test {
    let parsed = contract(
        "schema = 1
[[rule]]
id = \"small\"
max_size = { bytes = 512000 }
[[rule]]
id = \"small-docs\"
max_size = { bytes = 10, paths = [\"docs/**\", \"!**/*.snap\"] }
",
    )?;
    let first = rule(&parsed, 0)?;
    assert_eq!(
        first.pointer("/max_size/bytes"),
        Some(&Value::from(512_000))
    );
    assert_eq!(first.pointer("/max_size/paths"), None);
    let second = rule(&parsed, 1)?;
    assert_eq!(second.pointer("/max_size/bytes"), Some(&Value::from(10)));
    assert_eq!(
        second.pointer("/max_size/paths"),
        Some(&serde_json::json!(["docs/**", "!**/*.snap"]))
    );
    Ok(())
}

#[test]
fn forbids_content_parses_with_and_without_paths_and_per() -> Test {
    let parsed = contract(
        "schema = 1
[[rule]]
id = \"no-todo\"
forbids_content = { regex = \"TODO\" }
[[rule]]
id = \"no-key\"
forbids_content = { regex = '(?m)^-----BEGIN', paths = [\"**/*.pem\"], per = \"file\" }
",
    )?;
    let first = rule(&parsed, 0)?;
    assert_eq!(
        first.pointer("/forbids_content/regex"),
        Some(&Value::from("TODO"))
    );
    assert_eq!(first.pointer("/forbids_content/paths"), None);
    let second = rule(&parsed, 1)?;
    assert_eq!(
        second.pointer("/forbids_content/regex"),
        Some(&Value::from("(?m)^-----BEGIN"))
    );
    assert_eq!(
        second.pointer("/forbids_content/paths"),
        Some(&serde_json::json!(["**/*.pem"]))
    );
    assert_eq!(
        second.pointer("/forbids_content/per"),
        Some(&Value::from("file"))
    );
    Ok(())
}

#[test]
fn unknown_keys_are_refused() -> Test {
    let diagnostics = refused(
        "schema = 1
[[rule]]
id = \"x\"
max_size = { bytes = 1, kilobytes = 2 }
",
    )?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::UNKNOWN_KEY),
        "{diagnostics:?}"
    );
    let diagnostics = refused(
        "schema = 1
[[rule]]
id = \"x\"
forbids_content = { regex = \"a\", flags = \"i\" }
",
    )?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::UNKNOWN_KEY),
        "{diagnostics:?}"
    );
    Ok(())
}

#[test]
fn the_required_keys_and_the_types_are_checked() -> Test {
    for body in [
        "max_size = {}",
        "max_size = { paths = [\"a\"] }",
        "max_size = { bytes = \"big\" }",
        "max_size = { bytes = -1 }",
        "forbids_content = {}",
        "forbids_content = { paths = [\"a\"] }",
        "forbids_content = { regex = 3 }",
    ] {
        let text = format!("schema = 1\n[[rule]]\nid = \"x\"\n{body}\n");
        assert!(parse(&text).is_err(), "`{body}` was accepted");
    }
    Ok(())
}

#[test]
fn per_accepts_only_file() -> Test {
    let diagnostics = refused(
        "schema = 1
[[rule]]
id = \"x\"
forbids_content = { regex = \"a\", per = \"line\" }
",
    )?;
    assert!(!diagnostics.is_empty());
    Ok(())
}

#[test]
fn a_rule_has_exactly_one_primitive() -> Test {
    let diagnostics = refused(
        "schema = 1
[[rule]]
id = \"x\"
max_size = { bytes = 1 }
forbids_content = { regex = \"a\" }
",
    )?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::EXCLUSIVE_KEYS),
        "{diagnostics:?}"
    );
    let diagnostics = refused(
        "schema = 1
[[rule]]
id = \"x\"
forbids = [\"a\"]
max_size = { bytes = 1 }
",
    )?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::EXCLUSIVE_KEYS),
        "{diagnostics:?}"
    );
    Ok(())
}

#[test]
fn the_committed_schema_describes_both_primitives() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let rule = schema
        .pointer("/$defs/Rule/properties")
        .ok_or("the schema has no Rule")?;
    assert!(rule.get("max_size").is_some(), "no max_size in the schema");
    assert!(
        rule.get("forbids_content").is_some(),
        "no forbids_content in the schema"
    );
    let defs = schema.get("$defs").ok_or("no $defs")?;
    for name in ["MaxSize", "ForbidsContent"] {
        let def = defs.get(name).ok_or(format!("no {name} in the schema"))?;
        assert_eq!(def.get("additionalProperties"), Some(&Value::Bool(false)));
        assert!(
            def.get("required").is_some(),
            "{name} has required keys (`bytes`, `regex`)"
        );
    }
    Ok(())
}
