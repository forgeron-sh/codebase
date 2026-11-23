//! Milestone J3 acceptance check: a delegated import rule is certified end to end, with the real
//! dependency-cruiser (DEC-0012: Codebase certifies the tool instead of parsing source code).
//!
//! The test needs `depcruise` on the `PATH`. Without it the tests print a notice and pass, so
//! that a machine without Node can run the suite; CI sets `CODEBASE_REQUIRE_DELEGATE_TOOLS`,
//! and then a missing tool is a failure, never a skip.
//!
//! The fixture is `tests/fixtures/delegate/depcruise/import-rules`: `pass` and `fail` are two
//! small source trees under one `.dependency-cruiser.cjs` that forbids the domain from importing
//! the infrastructure. Its expectations were written from the rule, not from the tool's output.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_model::contract::{Date, Severity, parse};
use codebase_rules::delegate::{Host, certify, run_rule};
use codebase_rules::selftest::parse_expect;
use codebase_rules::{Failure, codes};

type Test = Result<(), Box<dyn Error>>;

const RULE: &str = "import-rules";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/delegate/depcruise/import-rules")
}

/// Whether `tool` is on the `PATH`; a notice, or a failure when CI requires it, when it is not.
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
        "SKIPPED: `{tool}` is not on the PATH; install it with `npm install --global dependency-cruiser@18.9.0` to run this test"
    );
    Ok(false)
}

fn environment() -> BTreeMap<OsString, OsString> {
    std::env::vars_os().collect()
}

fn today() -> Result<Date, Box<dyn Error>> {
    Date::new(2026, 11, 23).ok_or_else(|| "the test date".into())
}

struct Scratch(PathBuf);

impl Scratch {
    /// A copy of the fixture, to break on purpose.
    fn of_fixture() -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-depcruise-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        copy_tree(&fixture(), &dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// What `codebase rules test` does with the directory of a delegate rule.
fn certification(dir: &Path) -> Result<Result<Vec<String>, Failure>, Box<dyn Error>> {
    let contract = parse(&fs::read_to_string(dir.join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let expected = parse_expect(&fs::read_to_string(dir.join("expect.toml"))?)?;
    Ok(certify(
        &contract,
        RULE,
        &dir.join("pass"),
        &dir.join("fail"),
        &expected,
        &environment(),
        today()?,
    ))
}

fn problems(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    certification(dir)?.map_err(|failure| failure.to_string().into())
}

const PERMISSIVE: &str = "module.exports = { forbidden: [] };\n";
const FORBID_EVERYTHING: &str = "module.exports = { forbidden: [{ name: \"no-imports\", severity: \"error\", from: {}, to: {} }] };\n";

#[test]
fn the_selftest_fixtures_give_the_expected_result() -> Test {
    if !available("depcruise")? {
        return Ok(());
    }
    let found = problems(&fixture())?;
    assert!(found.is_empty(), "{found:#?}");
    Ok(())
}

#[test]
fn the_findings_of_the_fail_tree_are_exact() -> Test {
    if !available("depcruise")? {
        return Ok(());
    }
    let contract = parse(&fs::read_to_string(fixture().join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let host = Host {
        root: fixture().join("fail"),
        environment: environment(),
    };
    let found = run_rule(&contract, RULE, &host, today()?).map_err(|f| f.to_string())?;
    let summary: Vec<(&str, &str, Severity)> = found
        .iter()
        .map(|f| (f.code.as_str(), f.message.as_str(), f.severity))
        .collect();
    assert_eq!(
        summary,
        [
            (
                codes::DELEGATE_FINDING,
                "`src/domain/cart.js` imports `src/infra/db.js`, which rule `domain-is-pure` forbids",
                Severity::Error
            ),
            (
                codes::DELEGATE_FINDING,
                "`src/domain/order.js` imports `src/infra/db.js`, which rule `domain-is-pure` forbids",
                Severity::Error
            ),
        ]
    );
    let paths: Vec<Option<&str>> = found.iter().map(|f| f.path.as_deref()).collect();
    assert_eq!(
        paths,
        [Some("src/domain/cart.js"), Some("src/domain/order.js")]
    );
    assert!(
        found
            .iter()
            .all(|f| f.why == "the domain is pure: it never imports the infrastructure")
    );
    Ok(())
}

#[test]
fn a_wrong_config_makes_the_selftest_fail() -> Test {
    if !available("depcruise")? {
        return Ok(());
    }
    // A config that forbids nothing: the tool no longer catches what it should.
    let scratch = Scratch::of_fixture()?;
    fs::write(scratch.0.join("fail/.dependency-cruiser.cjs"), PERMISSIVE)?;
    let found = problems(&scratch.0)?;
    assert!(
        found
            .iter()
            .filter(|p| p.starts_with("fail: expected"))
            .count()
            == 2,
        "both expected findings are missing: {found:#?}"
    );
    assert!(found.iter().all(|p| p.starts_with("fail:")), "{found:#?}");
    Ok(())
}

#[test]
fn a_config_that_is_too_strict_makes_the_selftest_fail_on_the_pass_tree() -> Test {
    if !available("depcruise")? {
        return Ok(());
    }
    let scratch = Scratch::of_fixture()?;
    fs::write(
        scratch.0.join("pass/.dependency-cruiser.cjs"),
        FORBID_EVERYTHING,
    )?;
    let found = problems(&scratch.0)?;
    assert!(
        found.iter().any(|p| p.starts_with("pass: the rule fires")),
        "{found:#?}"
    );
    Ok(())
}

#[test]
fn a_config_the_tool_cannot_load_does_not_certify() -> Test {
    if !available("depcruise")? {
        return Ok(());
    }
    let scratch = Scratch::of_fixture()?;
    for tree in ["pass", "fail"] {
        fs::write(
            scratch.0.join(tree).join(".dependency-cruiser.cjs"),
            "module.exports = {{{ not javascript\n",
        )?;
    }
    let found = problems(&scratch.0)?;
    assert!(
        found.iter().any(|p| p.starts_with("pass: the rule fires")),
        "a tool that cannot start is a finding on the pass tree: {found:#?}"
    );
    assert!(
        found.iter().any(|p| p.starts_with("fail:")),
        "and the fail tree does not give what it should: {found:#?}"
    );
    Ok(())
}

#[test]
fn a_missing_tool_is_an_environment_failure_not_a_certification() -> Test {
    // Whatever is installed here: with an empty PATH the tool cannot be there.
    let contract = parse(&fs::read_to_string(fixture().join("rule.toml"))?)
        .map_err(|d| format!("rule.toml: {d:?}"))?;
    let expected = parse_expect(&fs::read_to_string(fixture().join("expect.toml"))?)?;
    let result = certify(
        &contract,
        RULE,
        &fixture().join("pass"),
        &fixture().join("fail"),
        &expected,
        &BTreeMap::new(),
        today()?,
    );
    match result {
        Err(Failure::Environment {
            program, install, ..
        }) => {
            assert_eq!(program, "depcruise");
            assert!(install.contains("npm install"), "{install}");
        }
        other => return Err(format!("an environment failure expected: {other:?}").into()),
    }
    Ok(())
}
