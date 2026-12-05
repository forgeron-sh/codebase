//! Milestone K3 (MIS-0061, DEC-0066): a repository turns the task cache off, never on.
//!
//! `[cache] enabled = false` is accepted and kept through a merge with a layer; `enabled = true`
//! is CBK-0613, located at the value; any other key of `[cache]` is unknown; the committed
//! schema has the table.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_contract::{codes, merge, parse};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn enabled_false_turns_the_cache_off_and_a_layer_keeps_it_off() -> Test {
    let contract =
        parse("schema = 1\n\n[cache]\nenabled = false\n").map_err(|d| format!("{d:?}"))?;
    assert_eq!(contract.cache.as_ref().and_then(|c| c.enabled), Some(false));
    // A layer that turns it off, a repository that says nothing: off.
    let layer = contract;
    let repository = parse("schema = 1\nname = \"r\"\n").map_err(|d| format!("{d:?}"))?;
    let merged = merge(&layer, &repository).map_err(|d| format!("{d:?}"))?;
    assert_eq!(merged.cache.as_ref().and_then(|c| c.enabled), Some(false));
    // Without the table, nothing is said: the machine decides.
    let plain = parse("schema = 1\n").map_err(|d| format!("{d:?}"))?;
    assert!(plain.cache.is_none());
    assert!(!serde_json::to_string(&plain)?.contains("cache"));
    Ok(())
}

#[test]
fn enabled_true_is_refused_at_its_value() -> Test {
    let source = "schema = 1\n\n[cache]\nenabled = true\n";
    let Err(diagnostics) = parse(source) else {
        return Err("`enabled = true` was accepted".into());
    };
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::CACHE_ON)
        .ok_or_else(|| format!("no {}: {diagnostics:?}", codes::CACHE_ON))?;
    assert_eq!(codes::CACHE_ON, "CBK-0613");
    assert_eq!(
        found.location.as_ref().map(|l| l.line),
        Some(4),
        "{found:?}"
    );
    assert!(
        found.what.contains("cannot turn the task cache on"),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn another_key_of_cache_is_unknown() -> Test {
    for source in [
        "schema = 1\n\n[cache]\nmax_size = \"1GiB\"\n",
        "schema = 1\n\n[cache]\nenabled = \"no\"\n",
    ] {
        let Err(diagnostics) = parse(source) else {
            return Err(format!("accepted: {source}").into());
        };
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == codes::UNKNOWN_KEY || d.code == codes::INVALID_TYPE),
            "{source}: {diagnostics:?}"
        );
    }
    Ok(())
}

#[test]
fn the_committed_schema_has_the_cache_table() -> Test {
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(root().join("schema/codebase-1.json"))?)?;
    let cache = schema
        .pointer("/properties/cache")
        .ok_or("no `cache` property in schema/codebase-1.json")?;
    assert!(cache.to_string().contains("CacheSettings"), "{cache}");
    let enabled = schema
        .pointer("/$defs/CacheSettings/properties/enabled")
        .ok_or("no `CacheSettings.enabled`")?;
    assert!(enabled.to_string().contains("boolean"), "{enabled}");
    Ok(())
}
