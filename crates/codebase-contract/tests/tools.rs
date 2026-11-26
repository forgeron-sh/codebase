//! MIS-0019 J3: the two keys the tool lock relies on, `[policy.tools] allow_tofu` (a boolean,
//! `true` unless set, the strictest value winning across layers) and `[toolchain] platforms`
//! (platform ids of `codebase-tools`, validated). They are in the types, in the validation,
//! in the layer merge and in `schema/codebase-1.json`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_contract::{Contract, Diagnostic, json_schema, merge, parse};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root()
            .join("tests/fixtures/contract/tools")
            .join(format!("{name}.toml")),
    )?)
}

fn contract(src: &str) -> Result<Contract, Box<dyn Error>> {
    parse(src).map_err(|d| format!("{d:?}").into())
}

fn refused(name: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    match parse(&fixture(name)?) {
        Ok(_) => Err(format!("{name}: parse accepted it").into()),
        Err(diagnostics) => Ok(diagnostics),
    }
}

#[test]
fn the_two_keys_are_read() -> Test {
    let contract = contract(&fixture("policy-and-platforms")?)?;
    assert!(!contract.allow_tofu());
    let platforms = contract.toolchain.ok_or("toolchain")?.platforms;
    assert_eq!(platforms, ["darwin-arm64", "linux-x64-gnu", "windows-x64"]);
    Ok(())
}

#[test]
fn trust_on_first_use_is_allowed_unless_a_contract_says_otherwise() -> Test {
    assert!(contract("schema = 1\n")?.allow_tofu());
    assert!(contract("schema = 1\n[policy.tools]\n")?.allow_tofu());
    assert!(contract("schema = 1\n[policy.tools]\nallow_tofu = true\n")?.allow_tofu());
    assert!(!contract("schema = 1\n[policy.tools]\nallow_tofu = false\n")?.allow_tofu());
    assert!(
        contract("schema = 1\n")?
            .toolchain
            .is_none_or(|toolchain| toolchain.platforms.is_empty()),
        "no platforms unless the contract lists some: the default is the caller's"
    );
    Ok(())
}

#[test]
fn an_unknown_platform_is_refused_at_its_line() -> Test {
    let found = refused("platform-unknown")?;
    assert_eq!(found.len(), 1);
    let one = found.first().ok_or("one")?;
    assert_eq!(one.code, "CBK-0108");
    assert_eq!(one.location.map(|place| place.line), Some(4));
    assert!(one.what.contains("darwin-riscv"), "{}", one.what);
    Ok(())
}

#[test]
fn a_platform_listed_twice_is_refused() -> Test {
    let found = refused("platform-duplicate")?;
    assert_eq!(found.len(), 1);
    let one = found.first().ok_or("one")?;
    assert_eq!(one.code, "CBK-0109");
    assert_eq!(one.location.map(|place| place.line), Some(4));
    assert!(one.what.contains("linux-x64-gnu"), "{}", one.what);
    Ok(())
}

#[test]
fn an_empty_list_of_platforms_is_refused() -> Test {
    let found = refused("platforms-empty")?;
    assert_eq!(found.len(), 1);
    let one = found.first().ok_or("one")?;
    assert_eq!(one.code, "CBK-0108");
    assert_eq!(one.location.map(|place| place.line), Some(4));
    Ok(())
}

#[test]
fn allow_tofu_must_be_a_boolean() -> Test {
    let found = refused("allow-tofu-string")?;
    assert_eq!(found.len(), 1);
    let one = found.first().ok_or("one")?;
    assert_eq!(one.code, "CBK-0107");
    assert_eq!(one.location.map(|place| place.line), Some(4));
    Ok(())
}

#[test]
fn an_unknown_key_of_policy_tools_is_refused_with_a_suggestion() -> Test {
    let found = refused("policy-tools-unknown-key")?;
    assert_eq!(found.len(), 1);
    let one = found.first().ok_or("one")?;
    assert_eq!(one.code, "CBK-0102");
    assert_eq!(one.location.map(|place| place.line), Some(4));
    assert!(one.what.contains("allow_tofu"), "{}", one.what);
    Ok(())
}

fn merged(base: &str, overlay: &str) -> Result<Contract, Box<dyn Error>> {
    merge(&contract(base)?, &contract(overlay)?).map_err(|d| format!("{d:?}").into())
}

fn policy(value: Option<bool>) -> String {
    match value {
        Some(flag) => format!("schema = 1\n[policy.tools]\nallow_tofu = {flag}\n"),
        None => "schema = 1\n".to_owned(),
    }
}

#[test]
fn the_strictest_allow_tofu_wins_across_layers() -> Test {
    let cases = [
        (Some(false), Some(true), false),
        (Some(true), Some(false), false),
        (Some(false), Some(false), false),
        (Some(true), Some(true), true),
        (Some(false), None, false),
        (None, Some(false), false),
        (Some(true), None, true),
        (None, Some(true), true),
        (None, None, true),
    ];
    for (base, overlay, expected) in cases {
        let result = merged(&policy(base), &policy(overlay))?;
        assert_eq!(result.allow_tofu(), expected, "{base:?} then {overlay:?}");
    }
    Ok(())
}

#[test]
fn a_repository_cannot_loosen_what_a_layer_forbids_even_without_locking() -> Test {
    // `false` of the layer is still in the merged contract when the repository says `true`.
    let result = merged(&policy(Some(false)), &policy(Some(true)))?;
    let value = result
        .policy
        .and_then(|p| p.tools)
        .and_then(|t| t.allow_tofu);
    assert_eq!(value, Some(false));
    Ok(())
}

#[test]
fn platforms_of_two_layers_are_joined_without_repeats() -> Test {
    let result = merged(
        "schema = 1\n[toolchain]\nplatforms = [\"darwin-arm64\", \"linux-x64-gnu\"]\n",
        "schema = 1\n[toolchain]\nplatforms = [\"linux-x64-gnu\", \"windows-x64\"]\n",
    )?;
    let platforms = result.toolchain.ok_or("toolchain")?.platforms;
    assert_eq!(platforms, ["darwin-arm64", "linux-x64-gnu", "windows-x64"]);
    Ok(())
}

#[test]
fn the_schema_knows_the_two_keys() -> Test {
    let schema: Value = serde_json::from_str(&json_schema())?;
    let tofu = schema.pointer("/$defs/PolicyTools/properties/allow_tofu");
    assert!(tofu.is_some(), "allow_tofu is not in the schema");
    let platforms = schema.pointer("/$defs/Toolchain/properties/platforms");
    assert!(platforms.is_some(), "platforms is not in the schema");
    let validator = jsonschema::validator_for(&schema)?;
    let valid: Value = toml::from_str(&fixture("policy-and-platforms")?)?;
    assert!(validator.is_valid(&valid));
    let invalid: Value = toml::from_str(&fixture("policy-tools-unknown-key")?)?;
    assert!(!validator.is_valid(&invalid));
    let invalid: Value = toml::from_str(&fixture("allow-tofu-string")?)?;
    assert!(!validator.is_valid(&invalid));
    Ok(())
}
