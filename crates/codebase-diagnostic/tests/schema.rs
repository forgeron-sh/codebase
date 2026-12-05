//! Milestone D1 acceptance check: the JSON Schema is generated from the Rust types, committed
//! at `schema/codebase-diagnostic-1.json`, in sync, closed, and accepts the golden diagnostics.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_diagnostic::json_schema;
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-diagnostic-1.json"))?;
    // Git may check the file out with CRLF line endings on Windows.
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        json_schema(),
        "schema/codebase-diagnostic-1.json is out of date: regenerate it with \
         `cargo run -p codebase-diagnostic --example generate-diagnostic-schema > schema/codebase-diagnostic-1.json`"
    );
    Ok(())
}

#[test]
fn the_schema_is_json_schema_2020_12_and_closed() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    assert_eq!(
        schema.get("$schema").and_then(Value::as_str),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(
        schema.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "unknown keys are errors, also in the schema"
    );
    for def in ["Range", "Edit"] {
        assert_eq!(
            schema.pointer(&format!("/$defs/{def}/additionalProperties")),
            Some(&Value::Bool(false)),
            "{def}"
        );
    }
    assert!(json_schema().contains("codebase-diagnostic/1"));
    Ok(())
}

#[test]
fn the_schema_accepts_the_golden_diagnostics_and_refuses_an_unknown_key() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let validator = jsonschema::validator_for(&schema)?;
    let mut seen = 0;
    for dir in fs::read_dir(root().join("crates/codebase-diagnostic/tests/fixtures"))? {
        let dir = dir?.path();
        if !dir.is_dir() {
            continue;
        }
        for file in fs::read_dir(&dir)? {
            let file = file?.path();
            if !file.to_string_lossy().ends_with(".golden.json") {
                continue;
            }
            let list: Vec<Value> = serde_json::from_slice(&fs::read(&file)?)?;
            for instance in list {
                assert!(
                    validator.is_valid(&instance),
                    "{}: {:?}",
                    file.display(),
                    validator
                        .iter_errors(&instance)
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                );
                let mut extra = instance.clone();
                extra
                    .as_object_mut()
                    .ok_or("not an object")?
                    .insert("offset".to_owned(), Value::from(3));
                assert!(!validator.is_valid(&extra), "{}", file.display());
                let mut other = instance;
                other["schema"] = Value::from("codebase-diagnostic/2");
                assert!(!validator.is_valid(&other), "{}", file.display());
                seen += 1;
            }
        }
    }
    assert!(seen >= 25, "{seen} diagnostics");
    Ok(())
}
