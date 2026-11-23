//! Milestone J3 acceptance check (MIS-0008): the Rust-only shop, `examples/shop-rust`, is
//! generated from the layers `base` and `rust` alone (`codebase new --shape rust-workspace`,
//! three `codebase add crate`), is conformant, and holds the same kind of contract as the
//! polyglot shop with a different layer: a leaf, a crate reached through one other, exact
//! versions, every crate in docs/ARCHITECTURE.md.
//!
//! The findings of the three violations are written by hand in
//! `tests/expect/shop/rust.<name>.json`.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use support::shop::{Case, Copy, apply, case_names, copy_example, expected};
use support::{Test, code, codebase, err, out, repo_root};

const TODAY: &str = "2026-11-23";

fn shop() -> PathBuf {
    repo_root().join("examples/shop-rust")
}

#[test]
fn the_rust_shop_is_conformant() -> Test {
    let output = codebase(&shop(), &["check", "--strict", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    let report: Value = serde_json::from_str(&out(&output))?;
    let summary = report.get("summary").ok_or("summary")?;
    assert_eq!(summary.get("errors").and_then(Value::as_u64), Some(0));
    assert_eq!(summary.get("warnings").and_then(Value::as_u64), Some(0));
    let findings = report
        .get("findings")
        .and_then(Value::as_array)
        .ok_or("findings")?;
    let rules: Vec<&str> = findings
        .iter()
        .filter_map(|f| f.get("rule").and_then(Value::as_str))
        .collect();
    // The secret scan is the only delegate rule: there is no TypeScript to read the imports of.
    assert_eq!(rules, ["no-secrets"]);
    Ok(())
}

#[test]
fn it_is_made_of_the_layers_base_and_rust_only() -> Test {
    let lock: toml::Table = fs::read_to_string(shop().join("codebase.lock"))?.parse()?;
    let sources: Vec<&str> = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("[[layer]]")?
        .iter()
        .filter_map(|layer| layer.get("source").and_then(toml::Value::as_str))
        .collect();
    assert_eq!(
        sources,
        ["path:../../layers/base", "path:../../layers/rust"]
    );
    let contract: toml::Table = fs::read_to_string(shop().join("codebase.toml"))?.parse()?;
    let extends: Vec<&str> = contract
        .get("extends")
        .and_then(toml::Value::as_array)
        .ok_or("extends")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(extends, sources);
    assert!(
        !shop().join("package.json").exists(),
        "no TypeScript in the Rust-only shop"
    );
    Ok(())
}

#[test]
fn it_is_three_crates_and_two_edges() -> Test {
    let output = codebase(&shop(), &["workspace", "--json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let model: Value = serde_json::from_str(&out(&output))?;
    let projects: BTreeSet<(&str, &str)> = model
        .get("projects")
        .and_then(Value::as_array)
        .ok_or("projects")?
        .iter()
        .filter_map(|p| {
            Some((
                p.get("id")?.as_str()?,
                p.get("kind").and_then(Value::as_str).unwrap_or("-"),
            ))
        })
        .collect();
    let expected: BTreeSet<(&str, &str)> = [
        (".", "repository"),
        ("crates/catalog", "crate"),
        ("crates/checkout", "crate"),
        ("crates/pricing", "crate"),
    ]
    .into_iter()
    .collect();
    assert_eq!(projects, expected);
    let edges: BTreeSet<(&str, &str)> = model
        .get("edges")
        .and_then(Value::as_array)
        .ok_or("edges")?
        .iter()
        .filter_map(|e| Some((e.get("from")?.as_str()?, e.get("to")?.as_str()?)))
        .collect();
    let expected: BTreeSet<(&str, &str)> = [
        ("crates/checkout", "crates/catalog"),
        ("crates/checkout", "crates/pricing"),
    ]
    .into_iter()
    .collect();
    assert_eq!(edges, expected);
    Ok(())
}

fn run_case(name: &str) -> Test {
    let case = Case::load("shop-rust-violations", name)?;
    let Copy {
        scratch: _scratch,
        dir,
    } = copy_example("shop-rust", name)?;
    let args = ["check", "--strict", "--format", "json", "--today", TODAY];
    assert_eq!(
        code(&codebase(&dir, &args)?),
        0,
        "{name}: green before the break"
    );

    apply(&dir, &shop(), &case.ops("break"))?;
    support::git(&dir, &["add", "-f", "-A"])?;
    let output = codebase(&dir, &args)?;
    assert_eq!(
        i64::from(code(&output)),
        case.exit(),
        "{name}: {}",
        err(&output)
    );
    assert!(err(&output).is_empty(), "{name}: {}", err(&output));
    assert_eq!(
        out(&output),
        expected(&format!("rust.{name}"))?,
        "{name}: the findings differ from tests/expect/shop/rust.{name}.json"
    );

    apply(&dir, &shop(), &case.ops("fix"))?;
    support::git(&dir, &["add", "-f", "-A"])?;
    let output = codebase(&dir, &args)?;
    assert_eq!(
        code(&output),
        0,
        "{name}: after the printed fix: {}",
        out(&output)
    );
    Ok(())
}

#[test]
fn the_catalog_depending_on_the_pricing_crate() -> Test {
    run_case("catalog-depends-on-pricing")
}

#[test]
fn a_requirement_that_is_not_exact() -> Test {
    run_case("serde-without-an-exact-version")
}

#[test]
fn a_crate_absent_from_the_architecture() -> Test {
    run_case("crate-missing-from-architecture")
}

#[test]
fn every_case_is_tested() -> Test {
    assert_eq!(
        case_names("shop-rust-violations")?,
        [
            "catalog-depends-on-pricing",
            "crate-missing-from-architecture",
            "serde-without-an-exact-version"
        ]
    );
    Ok(())
}
