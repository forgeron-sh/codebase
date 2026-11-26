//! The JSON Schema of `codebase.lock`, `schema/codebase-lock-1.json` (MIS-0019 J1). The lock
//! had no schema: this one is written by hand, because the layers and files of the lock are
//! types of `codebase-template`, and kept in step by these tests: it accepts every lock of
//! the repository, refuses what the reader refuses, and names the keys and platform ids the
//! reader knows.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_tools::{PLATFORM_KEYS, Platform, TOOL_KEYS, VERIFIED_KINDS};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text_of(path: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join(path))?.replace("\r\n", "\n"))
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&text_of(
        "schema/codebase-lock-1.json",
    )?)?)
}

fn lock_json(text: &str) -> Result<Value, Box<dyn Error>> {
    Ok(toml::from_str::<Value>(text)?)
}

fn accepts(text: &str) -> Result<bool, Box<dyn Error>> {
    let validator = jsonschema::validator_for(&schema()?)?;
    Ok(validator.is_valid(&lock_json(text)?))
}

fn names(value: Option<&Value>) -> BTreeSet<String> {
    value
        .and_then(Value::as_object)
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn the_schema_is_json_schema_2020_12_and_closed() -> Test {
    let schema = schema()?;
    assert_eq!(
        schema.get("$schema").and_then(Value::as_str),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(
        schema.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "unknown keys are errors, also in the schema"
    );
    assert_eq!(
        names(schema.get("properties")),
        ["files", "layer", "tool", "version"]
            .map(String::from)
            .into()
    );
    Ok(())
}

#[test]
fn the_keys_of_the_schema_are_the_keys_of_the_reader() -> Test {
    let schema = schema()?;
    let expected =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    assert_eq!(
        names(schema.pointer("/$defs/tool/properties")),
        expected(&TOOL_KEYS)
    );
    assert_eq!(
        names(schema.pointer("/$defs/platform/properties")),
        expected(&PLATFORM_KEYS)
    );
    for def in ["tool", "platform"] {
        assert_eq!(
            schema.pointer(&format!("/$defs/{def}/additionalProperties")),
            Some(&Value::Bool(false)),
            "{def}"
        );
    }
    Ok(())
}

#[test]
fn the_platform_ids_of_the_schema_are_the_platform_list() -> Test {
    let schema = schema()?;
    let listed: BTreeSet<String> = schema
        .pointer("/$defs/tool/properties/platform/propertyNames/enum")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let known: BTreeSet<String> = Platform::ALL.iter().map(|p| p.id().to_owned()).collect();
    assert_eq!(listed, known);
    Ok(())
}

#[test]
fn the_verified_kinds_of_the_schema_are_the_kinds_of_the_reader() -> Test {
    let schema = schema()?;
    let pattern = schema
        .pointer("/$defs/platform/properties/verified/items/pattern")
        .and_then(Value::as_str)
        .ok_or("no pattern for the verified values")?;
    for kind in VERIFIED_KINDS {
        assert!(pattern.contains(kind), "{kind}");
    }
    assert!(pattern.contains("tofu"));
    Ok(())
}

#[test]
fn every_valid_lock_of_the_repository_is_accepted() -> Test {
    for path in [
        "tests/expect/tools/lock-two-tools.toml",
        "codebase.lock",
        "examples/shop/codebase.lock",
        "examples/shop-rust/codebase.lock",
    ] {
        assert!(accepts(&text_of(path)?)?, "{path}");
    }
    Ok(())
}

#[test]
fn what_the_reader_refuses_the_schema_refuses() -> Test {
    let text = text_of("tests/expect/tools/lock-two-tools.toml")?;
    let sha = "2222222222222222222222222222222222222222222222222222222222222222";
    let verified = "verified = [\"checksums:pgp:acme-release-keys\"]\n";
    let cases = [
        ("version = 1\n", "version = 2\n"),
        (
            "version = \"2.0.1\"\n",
            "version = \"2.0.1\"\nchannel = \"x\"\n",
        ),
        (verified, &format!("{verified}size = 12\n")),
        ("version = \"2.0.1\"\n", ""),
        ("version = \"2.0.1\"", "version = 2"),
        (
            "[tool.platform.darwin-arm64]",
            "[tool.platform.darwin-riscv]",
        ),
        (sha, &sha.to_uppercase().replace('2', "A")),
        (sha, sha.get(1..).ok_or("short")?),
        (
            "https://downloads.acme.example/fmt",
            "http://downloads.acme.example/fmt",
        ),
        (verified.trim_end(), "verified = []"),
        (verified.trim_end(), "verified = [\"magic:acme\"]"),
        (verified.trim_end(), "verified = [\"tofu:x\"]"),
        ("version = \"2.0.1\"", "version = \"latest\""),
        ("name = \"acme-fmt\"", "name = \"\""),
    ];
    for (from, to) in cases {
        assert!(text.contains(from), "{from}");
        let broken = text.replacen(from, to, 1);
        assert!(!accepts(&broken)?, "{from} -> {to}");
    }
    Ok(())
}
