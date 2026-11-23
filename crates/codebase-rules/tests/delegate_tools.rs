//! The real tools of design/03 section 3.5 other than dependency-cruiser (that is
//! `delegate_depcruise.rs`): cargo-deny certified through the fixtures of a rule. The tests skip
//! with a notice when the tool is not on the `PATH`, and fail instead when
//! `CODEBASE_REQUIRE_DELEGATE_TOOLS` is set (CI installs cargo-deny).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_model::contract::{Date, parse};
use codebase_rules::delegate::certify;
use codebase_rules::selftest::parse_expect;

type Test = Result<(), Box<dyn Error>>;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/delegate/cargo-deny/no-banned-crate")
}

fn available(tool: &str) -> Result<bool, Box<dyn Error>> {
    let found = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            ["", ".exe", ".cmd", ".bat"]
                .iter()
                .any(|extension| dir.join(format!("{tool}{extension}")).is_file())
        })
    });
    if found {
        return Ok(true);
    }
    if std::env::var_os("CODEBASE_REQUIRE_DELEGATE_TOOLS").is_some() {
        return Err(format!(
            "`{tool}` is not on the PATH and CODEBASE_REQUIRE_DELEGATE_TOOLS is set"
        )
        .into());
    }
    eprintln!(
        "SKIPPED: `{tool}` is not on the PATH; install it with `cargo install cargo-deny --version 0.21.0 --locked` to run this test"
    );
    Ok(false)
}

#[test]
fn cargo_deny_is_certified_by_a_banned_crate() -> Test {
    if !available("cargo-deny")? {
        return Ok(());
    }
    let dir = fixture();
    let contract = parse(&fs::read_to_string(dir.join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let expected = parse_expect(&fs::read_to_string(dir.join("expect.toml"))?)?;
    let today = Date::new(2026, 11, 23).ok_or("the test date")?;
    let problems = certify(
        &contract,
        "no-banned-crate",
        &dir.join("pass"),
        &dir.join("fail"),
        &expected,
        &std::env::vars_os().collect(),
        today,
    )
    .map_err(|f| f.to_string())?;
    assert!(problems.is_empty(), "{problems:#?}");
    Ok(())
}
