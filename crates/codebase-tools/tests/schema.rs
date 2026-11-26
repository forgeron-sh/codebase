//! Milestone J3 acceptance check: the JSON Schema is generated from the Rust types,
//! committed at `schema/codebase-tool-manifest-1.json`, in sync, and accepts every valid
//! fixture; every error code of the crate is described once in `docs/tools.md`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{codes, json_schema};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-tool-manifest-1.json"))?;
    // Git may check the file out with CRLF line endings on Windows.
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        json_schema(),
        "schema/codebase-tool-manifest-1.json is out of date: regenerate it with \
         `cargo run -p codebase-tools --example generate-tool-schema > schema/codebase-tool-manifest-1.json`"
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
    let platforms = schema
        .pointer("/$defs/Platform")
        .ok_or("no Platform in the schema")?
        .to_string();
    for id in [
        "darwin-arm64",
        "linux-x64-musl",
        "windows-arm64",
        "linux-x64",
    ] {
        assert!(platforms.contains(id), "{id}");
    }
    Ok(())
}

#[test]
fn the_schema_accepts_every_valid_fixture_and_refuses_an_unknown_key() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let validator = jsonschema::validator_for(&schema)?;
    let mut seen = 0;
    for entry in fs::read_dir(root().join("tests/fixtures/tools/valid"))? {
        let path = entry?.path();
        let text = fs::read_to_string(&path)?;
        let instance: Value = toml::from_str(&text)?;
        assert!(
            validator.is_valid(&instance),
            "{}: {:?}",
            path.display(),
            validator
                .iter_errors(&instance)
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
        );
        let mut extra = instance.clone();
        extra
            .as_object_mut()
            .ok_or("not an object")?
            .insert("maintainer".to_owned(), Value::String("someone".to_owned()));
        assert!(!validator.is_valid(&extra), "{}", path.display());
        seen += 1;
    }
    assert!(seen >= 3);
    Ok(())
}

#[test]
fn the_schema_refuses_what_the_parser_refuses_structurally() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let validator = jsonschema::validator_for(&schema)?;
    for name in ["schema-2", "unknown-key", "unknown-platform"] {
        let text = fs::read_to_string(
            root()
                .join("tests/fixtures/tools/invalid")
                .join(format!("{name}.toml")),
        )?;
        let instance: Value = toml::from_str(&text)?;
        assert!(!validator.is_valid(&instance), "{name}");
    }
    Ok(())
}

/// The `CBK-nnnn` codes written in a text, in order.
fn codes_in(text: &str) -> Vec<String> {
    text.split("CBK-")
        .skip(1)
        .filter_map(|rest| rest.get(..4))
        .filter(|digits| digits.chars().all(|c| c.is_ascii_digit()))
        .map(|digits| format!("CBK-{digits}"))
        .collect()
}

#[test]
fn every_code_of_the_crate_is_listed_and_listed_once() -> Test {
    let source =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/diagnostic.rs"))?;
    let mut defined = codes_in(&source);
    // A code may be repeated in a doc comment of the file.
    defined.sort();
    defined.dedup();
    let mut listed: Vec<String> = codes::ALL.iter().map(|c| (*c).to_owned()).collect();
    listed.sort();
    assert_eq!(
        defined, listed,
        "a code of diagnostic.rs is missing from `codes::ALL`"
    );
    let unique: std::collections::BTreeSet<_> = listed.iter().collect();
    assert_eq!(unique.len(), listed.len(), "a code is used twice");

    let docs = fs::read_to_string(root().join("docs/tools.md"))?;
    let written = codes_in(&docs);
    for code in codes::ALL {
        let count = written.iter().filter(|w| w.as_str() == code).count();
        assert_eq!(count, 1, "{code} appears {count} times in docs/tools.md");
    }
    assert_eq!(
        written.len(),
        codes::ALL.len(),
        "docs/tools.md names a code the crate does not have"
    );
    Ok(())
}
