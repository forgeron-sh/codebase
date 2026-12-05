//! Milestone D1 acceptance check: the diagnostic type, its JSON form, the rules of its ranges
//! and paths, and `to_finding` field by field.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_contract::Severity;
use codebase_diagnostic::{Diagnostic, DiagnosticError, Edit, Range, SCHEMA, stamp};
use serde_json::{Value, json};

type Test = Result<(), Box<dyn Error>>;

fn full() -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        "eslint(no-unused-vars)",
        Severity::Warning,
        "src/a.js",
        Range::at(2, 5).to(2, 11),
        "Variable 'unused' is declared but never used.",
    );
    diagnostic.normalized_rule = Some("no-unused-vars".to_owned());
    diagnostic.fix_text = Some("Consider removing this declaration.".to_owned());
    diagnostic.detail = Some("the engine said\nthis".to_owned());
    diagnostic.docs = Some("https://oxc.rs/docs/no-unused-vars.html".to_owned());
    diagnostic.edits = vec![Edit {
        path: "src/a.js".to_owned(),
        range: Range::at(2, 1).to(3, 1),
        new_text: String::new(),
    }];
    stamp(vec![diagnostic], "lint", "oxlint", "1.96.0").remove(0)
}

fn minimal() -> Diagnostic {
    Diagnostic::new("r", Severity::Error, "a.rs", Range::at(3, 4), "m")
}

#[test]
fn a_diagnostic_survives_a_round_trip_through_json() -> Test {
    for diagnostic in [full(), minimal()] {
        let text = serde_json::to_string(&diagnostic)?;
        let back = Diagnostic::from_json(&text)?;
        assert_eq!(back, diagnostic);
    }
    Ok(())
}

#[test]
fn the_json_form_names_its_schema_and_leaves_out_what_is_absent() -> Test {
    let value = serde_json::to_value(minimal())?;
    assert_eq!(value.get("schema"), Some(&json!(SCHEMA)));
    assert_eq!(SCHEMA, "codebase-diagnostic/1");
    for absent in ["normalized_rule", "fix_text", "detail", "edits", "docs"] {
        assert!(value.get(absent).is_none(), "{absent} is serialised");
    }
    assert_eq!(
        value.get("range"),
        Some(&json!({ "line": 3, "column": 4 })),
        "an absent end is not written"
    );
    let value = serde_json::to_value(full())?;
    assert_eq!(
        value.pointer("/range"),
        Some(&json!({ "line": 2, "column": 5, "end_line": 2, "end_column": 11 }))
    );
    assert_eq!(value.pointer("/severity"), Some(&json!("warning")));
    Ok(())
}

#[test]
fn an_unknown_field_or_another_schema_is_refused() -> Test {
    let base = serde_json::to_value(full())?;
    let mut extra = base.clone();
    extra["offset"] = json!(12);
    assert!(Diagnostic::from_json(&extra.to_string()).is_err());

    let mut in_range = base.clone();
    in_range["range"]["byte"] = json!(1);
    assert!(Diagnostic::from_json(&in_range.to_string()).is_err());

    let mut in_edit = base.clone();
    in_edit["edits"][0]["offset"] = json!(1);
    assert!(Diagnostic::from_json(&in_edit.to_string()).is_err());

    let mut other = base;
    other["schema"] = json!("codebase-diagnostic/2");
    assert!(Diagnostic::from_json(&other.to_string()).is_err());
    Ok(())
}

#[test]
fn from_json_checks_what_the_schema_cannot_say() -> Test {
    let mut value = serde_json::to_value(full())?;
    value["range"] = json!({ "line": 0, "column": 1 });
    let error = Diagnostic::from_json(&value.to_string()).err();
    assert!(
        matches!(error, Some(DiagnosticError::Range(_))),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn range_rules_end_not_before_start_and_one_based() {
    let ok = [
        Range::at(1, 1),
        Range::at(1, 1).to(1, 1),
        Range::at(2, 5).to(2, 11),
        Range::at(2, 9).to(3, 1),
        Range::at(2, 9).to(3, 2),
        Range {
            line: 2,
            column: 9,
            end_line: Some(4),
            end_column: None,
        },
        Range {
            line: 2,
            column: 9,
            end_line: None,
            end_column: Some(12),
        },
    ];
    for range in ok {
        assert!(range.validate().is_ok(), "{range:?}");
    }
    let bad = [
        Range::at(0, 1),
        Range::at(1, 0),
        Range::at(2, 5).to(1, 9),
        Range::at(2, 5).to(2, 4),
        Range::at(2, 5).to(0, 1),
        Range::at(2, 5).to(3, 0),
        Range {
            line: 2,
            column: 9,
            end_line: None,
            end_column: Some(3),
        },
    ];
    for range in bad {
        assert!(
            matches!(range.validate(), Err(DiagnosticError::Range(_))),
            "{range:?}"
        );
    }
}

#[test]
fn a_diagnostic_is_valid_only_with_valid_ranges_and_relative_paths() {
    assert!(full().validate().is_ok());
    assert!(minimal().validate().is_ok());

    let mut bad = full();
    bad.range = Range::at(3, 3).to(2, 1);
    assert!(matches!(bad.validate(), Err(DiagnosticError::Range(_))));

    let mut bad = full();
    if let Some(edit) = bad.edits.first_mut() {
        edit.range = Range::at(0, 0);
    }
    assert!(
        matches!(bad.validate(), Err(DiagnosticError::Range(_))),
        "the ranges of the edits are checked too"
    );

    for path in [
        "/etc/passwd",
        "C:/x.rs",
        "a\\b.rs",
        "../x.rs",
        "a/../../x",
        "",
    ] {
        let mut bad = minimal();
        bad.path = path.to_owned();
        assert!(
            matches!(bad.validate(), Err(DiagnosticError::Path(_))),
            "{path:?}"
        );
    }
    let mut bad = full();
    if let Some(edit) = bad.edits.first_mut() {
        edit.path = "/abs".to_owned();
    }
    assert!(matches!(bad.validate(), Err(DiagnosticError::Path(_))));

    let mut bad = minimal();
    bad.rule = String::new();
    assert!(matches!(
        bad.validate(),
        Err(DiagnosticError::Empty("rule"))
    ));
}

/// Every key of every `properties` object in a JSON Schema.
fn property_names(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get("properties") {
                out.extend(properties.keys().cloned());
            }
            for child in map.values() {
                property_names(child, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| property_names(item, out)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

#[test]
fn no_field_of_the_schema_is_a_byte_offset() -> Test {
    let schema: Value = serde_json::from_str(&codebase_diagnostic::json_schema())?;
    let mut names = Vec::new();
    property_names(&schema, &mut names);
    assert!(names.iter().any(|n| n == "end_column"), "{names:?}");
    for name in &names {
        for word in ["offset", "byte", "utf16", "utf8"] {
            assert!(!name.contains(word), "{name}");
        }
    }
    Ok(())
}

#[test]
fn stamp_sets_who_said_it_on_every_diagnostic() {
    let stamped = stamp(vec![minimal(), minimal()], "format", "rustfmt", "1.8.0");
    assert_eq!(stamped.len(), 2);
    for diagnostic in stamped {
        assert_eq!(diagnostic.capability, "format");
        assert_eq!(diagnostic.engine, "rustfmt");
        assert_eq!(diagnostic.engine_version, "1.8.0");
    }
}

const BASE: &str = "https://docs.codebase.invalid/r/";

#[test]
fn to_finding_maps_every_field_and_keeps_the_rest_in_the_detail() {
    let finding = full().to_finding("CBK-0710", "a lint is clean", BASE);
    assert_eq!(
        finding.rule, "lint",
        "the rule of a finding is the capability"
    );
    assert_eq!(finding.code, "CBK-0710");
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.project, None);
    assert_eq!(finding.path.as_deref(), Some("src/a.js"));
    assert_eq!(finding.line, Some(2));
    assert_eq!(
        finding.message,
        "Variable 'unused' is declared but never used."
    );
    assert_eq!(finding.why, "a lint is clean");
    assert_eq!(finding.fix, "Consider removing this declaration.");
    assert_eq!(finding.docs, "https://oxc.rs/docs/no-unused-vars.html");
    assert_eq!(
        finding.detail.as_deref(),
        Some(
            "engine: oxlint 1.96.0\nrule: eslint(no-unused-vars)\n\
             normalized-rule: no-unused-vars\nrange: 2:5-2:11\nedits: 1\n\
             the engine said\nthis"
        )
    );
}

#[test]
fn to_finding_has_a_default_fix_and_docs_when_the_engine_gave_none() {
    let mut diagnostic = minimal();
    diagnostic.capability = "format".to_owned();
    diagnostic.engine = "rustfmt".to_owned();
    diagnostic.engine_version = "1.8.0".to_owned();
    let finding = diagnostic.to_finding("CBK-0711", "why", BASE);
    assert_eq!(finding.rule, "format");
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(
        finding.fix,
        "Fix it as the rustfmt rule `r` says; see the detail."
    );
    assert_eq!(finding.docs, "https://docs.codebase.invalid/r/format");
    assert_eq!(
        finding.detail.as_deref(),
        Some("engine: rustfmt 1.8.0\nrule: r\nrange: 3:4")
    );
}

#[test]
fn the_findings_of_a_diagnostic_serialise_like_any_finding() -> Test {
    let finding = full().to_finding("CBK-0710", "why", BASE);
    let value = serde_json::to_value(&finding)?;
    for key in [
        "rule", "code", "severity", "path", "line", "message", "why", "fix", "docs", "detail",
    ] {
        assert!(value.get(key).is_some(), "{key}");
    }
    Ok(())
}

#[test]
fn the_golden_files_of_the_parsers_are_valid_diagnostics() -> Test {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut seen = 0;
    for dir in fs::read_dir(&root)? {
        let dir = dir?.path();
        if !dir.is_dir() {
            continue;
        }
        for file in fs::read_dir(&dir)? {
            let file = file?.path();
            let name = file.to_string_lossy();
            if !name.ends_with(".golden.json") {
                continue;
            }
            let diagnostics: Vec<Diagnostic> = serde_json::from_slice(&fs::read(&file)?)?;
            assert!(!diagnostics.is_empty(), "{name}");
            for diagnostic in &diagnostics {
                diagnostic.validate().map_err(|e| format!("{name}: {e}"))?;
            }
            seen += 1;
        }
    }
    assert!(seen >= 7, "{seen} golden files");
    Ok(())
}
