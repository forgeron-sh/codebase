//! Milestone J2 acceptance check: the JSON Schema is generated from the Rust types,
//! committed at `schema/codebase-1.json`, in sync, and agrees with the parser on the
//! structural cases. The validator is the independent `jsonschema` crate.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_contract::json_schema;
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(kind: &str, name: &str) -> Result<Value, Box<dyn Error>> {
    let path = root()
        .join("tests/fixtures/contract")
        .join(kind)
        .join(format!("{name}.toml"));
    let text = fs::read_to_string(path)?;
    Ok(toml::from_str::<Value>(&text)?)
}

fn committed() -> Result<Value, Box<dyn Error>> {
    let text = fs::read_to_string(root().join("schema/codebase-1.json"))?;
    Ok(serde_json::from_str(&text)?)
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-1.json"))?;
    // Git may check the file out with CRLF line endings on Windows.
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        json_schema(),
        "schema/codebase-1.json is out of date: regenerate it with \
         `cargo run -p codebase-contract --example generate-contract-schema > schema/codebase-1.json`"
    );
    Ok(())
}

#[test]
fn the_schema_is_json_schema_2020_12_and_closed() -> Test {
    let schema = committed()?;
    assert_eq!(
        schema.get("$schema").and_then(Value::as_str),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));
    assert_eq!(
        schema.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "unknown keys are errors, also in the schema"
    );
    let required = schema.get("required").and_then(Value::as_array);
    assert_eq!(required.map(Vec::len), Some(1));
    Ok(())
}

#[test]
fn the_schema_accepts_the_worked_examples_and_valid_fixtures() -> Test {
    let validator = jsonschema::validator_for(&committed()?)?;
    for name in ["minimal", "forgeron", "fonderie", "all-sections"] {
        let instance = fixture("valid", name)?;
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
    Ok(())
}

#[test]
fn the_schema_rejects_the_structurally_invalid_fixtures() -> Test {
    let validator = jsonschema::validator_for(&committed()?)?;
    // The cases a JSON Schema can express. The others (overlapping kinds, duplicate ids,
    // expiry, rule shape, exact versions...) are cross-field rules reported by the parser.
    for name in [
        "unknown-key-in-kind",
        "unknown-key-top-level",
        "unknown-key-in-rule",
        "unknown-key-in-toolchain",
        "unknown-key-no-suggestion",
        "missing-schema",
        "schema-not-integer",
        "schema-newer",
        "schema-zero",
        "wrong-type",
        "missing-field",
        "invalid-enum-value",
        "waiver-incomplete",
    ] {
        let instance = fixture("invalid", name)?;
        assert!(
            !validator.is_valid(&instance),
            "{name}: the schema accepted an invalid contract"
        );
    }
    Ok(())
}

#[test]
fn the_validator_is_not_vacuous() -> Test {
    let validator = jsonschema::validator_for(&committed()?)?;
    let bad: Value = serde_json::json!({"schema": 1, "kinds": {"app": {"paths": "apps/*"}}});
    assert!(!validator.is_valid(&bad));
    let good: Value = serde_json::json!({"schema": 1, "kinds": {"app": {"paths": ["apps/*"]}}});
    assert!(validator.is_valid(&good));
    Ok(())
}
