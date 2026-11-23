//! Milestone J2 acceptance check (MIS-0008): every injected violation yields exactly the
//! expected findings, and the fix it prints works.
//!
//! Twelve cases, `tests/fixtures/shop-violations/<name>/case.toml`: a small patch applied to a
//! temporary copy of `examples/shop` (never to the committed tree), the findings that
//! `codebase check --strict --format json` must give, written by hand in
//! `tests/expect/shop/<name>.json`, then the printed fix, and a green check. The text of each
//! finding comes from the specification (design/03 section 3 and the messages of the rules),
//! not from a run.
//!
//! The commit message of the twelfth case is checked the way the hook does it: the staged
//! change passes `check --staged`, the message passes or fails `commit-msg`.
//!
//! The dependency-cruiser case needs the tool on the `PATH`: without it the test prints a
//! `SKIPPED` notice, unless `CODEBASE_REQUIRE_DELEGATE_TOOLS` is set, which fails it.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;
use support::shop::{Case, Copy, apply, case_names, copy_example, expected};
use support::{Test, code, codebase, err, git, out, repo_root};

const TODAY: &str = "2026-11-23";

const TWELVE: [&str; 12] = [
    "app-imported-by-a-package",
    "bad-commit-message",
    "caret-version-in-an-app",
    "committed-env-file",
    "expired-waiver",
    "missing-readme",
    "project-missing-from-architecture",
    "storefront-depends-on-admin",
    "unclassified-directory",
    "unpinned-rust-toolchain",
    "waiver-on-a-locked-rule",
    "wrong-licence",
];

fn pristine() -> std::path::PathBuf {
    repo_root().join("examples/shop")
}

fn stage(dir: &Path) -> Test {
    // `-f`: a committed `.env` is in `.gitignore`, so it takes a forced add.
    git(dir, &["add", "-f", "-A"])?;
    Ok(())
}

fn check(dir: &Path, extra: &[&str]) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let mut args = vec!["check", "--strict", "--format", "json", "--today", TODAY];
    args.extend_from_slice(extra);
    codebase(dir, &args)
}

/// The shop after the fix is conform: nothing but the two delegate rules `--delegates` runs.
fn assert_green(dir: &Path, what: &str) -> Test {
    let output = check(dir, &[])?;
    assert_eq!(
        code(&output),
        0,
        "{what}: {}\n{}",
        out(&output),
        err(&output)
    );
    let report: Value = serde_json::from_str(&out(&output))?;
    let summary = report.get("summary").ok_or("summary")?;
    for key in ["errors", "warnings"] {
        assert_eq!(
            summary.get(key).and_then(Value::as_u64),
            Some(0),
            "{what}: {report}"
        );
    }
    let rules: BTreeSet<&str> = report
        .get("findings")
        .and_then(Value::as_array)
        .ok_or("findings")?
        .iter()
        .filter_map(|f| f.get("rule").and_then(Value::as_str))
        .collect();
    assert_eq!(
        rules,
        BTreeSet::from(["import-rules", "no-secrets"]),
        "{what}: only the delegate rules are left\n{report}"
    );
    Ok(())
}

fn run_case(name: &str) -> Test {
    let case = Case::load("shop-violations", name)?;
    let Copy {
        scratch: _scratch,
        dir,
    } = copy_example("shop", name)?;
    // The shop as committed is green before anything is broken.
    assert_green(&dir, "before the break")?;

    apply(&dir, &pristine(), &case.ops("break"))?;
    stage(&dir)?;

    if case.text("mode") == Some("commit-msg") {
        return run_commit_message(&case, &dir);
    }

    let output = check(&dir, &[])?;
    assert_eq!(
        i64::from(code(&output)),
        case.exit(),
        "{name}\n{}\n{}",
        out(&output),
        err(&output)
    );
    if case.text("expect") == Some("stderr") {
        // The contract is refused before a rule runs: a diagnostic on stderr, no findings.
        let want: Value = serde_json::from_str(&expected(name)?)?;
        assert!(out(&output).is_empty(), "{name}: {}", out(&output));
        assert_eq!(
            Some(err(&output).as_str()),
            want.get("stderr").and_then(Value::as_str),
            "{name}: the diagnostic differs from tests/expect/shop/{name}.json"
        );
        assert_eq!(want.get("exit").and_then(Value::as_i64), Some(case.exit()));
    } else {
        assert!(err(&output).is_empty(), "{name}: {}", err(&output));
        assert_eq!(
            out(&output),
            expected(name)?,
            "{name}: the findings differ from tests/expect/shop/{name}.json"
        );
    }

    apply(&dir, &pristine(), &case.ops("fix"))?;
    stage(&dir)?;
    assert_green(&dir, &format!("{name}: after the printed fix"))
}

fn run_commit_message(case: &Case, dir: &Path) -> Test {
    let name = case.name.as_str();
    // The staged change alone is conform: `--staged` looks at the project of the staged file.
    let staged = check(dir, &["--staged"])?;
    assert_eq!(
        code(&staged),
        0,
        "{name}: {}\n{}",
        out(&staged),
        err(&staged)
    );
    assert_eq!(
        out(&staged),
        expected(&format!("{name}.staged"))?,
        "{name}: the staged check"
    );

    let message = dir.join("COMMIT_EDITMSG");
    fs::write(&message, case.text("message").ok_or("message")?)?;
    let file = message.to_string_lossy().into_owned();
    let output = codebase(
        dir,
        &["commit-msg", &file, "--format", "json", "--today", TODAY],
    )?;
    assert_eq!(
        i64::from(code(&output)),
        case.exit(),
        "{name}: {}",
        err(&output)
    );
    assert_eq!(
        out(&output),
        expected(name)?,
        "{name}: the finding differs from tests/expect/shop/{name}.json"
    );

    fs::write(&message, case.text("fixed_message").ok_or("fixed_message")?)?;
    let output = codebase(
        dir,
        &["commit-msg", &file, "--format", "json", "--today", TODAY],
    )?;
    assert_eq!(code(&output), 0, "{name}: after the fix: {}", out(&output));
    Ok(())
}

macro_rules! cases {
    ($($test:ident => $name:literal),* $(,)?) => {
        $(
            #[test]
            fn $test() -> Test {
                run_case($name)
            }
        )*
    };
}

cases! {
    an_app_imported_by_a_package => "app-imported-by-a-package",
    the_storefront_depending_on_the_admin => "storefront-depends-on-admin",
    a_package_without_a_readme => "missing-readme",
    a_project_absent_from_the_architecture => "project-missing-from-architecture",
    a_wrong_licence_in_a_folder => "wrong-licence",
    a_caret_version_in_an_app => "caret-version-in-an-app",
    an_unpinned_rust_toolchain => "unpinned-rust-toolchain",
    an_unclassified_directory => "unclassified-directory",
    an_expired_waiver => "expired-waiver",
    a_waiver_on_a_locked_rule => "waiver-on-a-locked-rule",
    a_committed_env_file => "committed-env-file",
    a_bad_commit_message => "bad-commit-message",
}

#[test]
fn there_are_twelve_cases_and_one_expectation_for_each() -> Test {
    assert_eq!(case_names("shop-violations")?, TWELVE);
    let mut found: Vec<String> = Vec::new();
    for entry in fs::read_dir(repo_root().join("tests/expect/shop"))? {
        let file = entry?.file_name().to_string_lossy().into_owned();
        // `<case>.json`; the files with a second dot belong to a case (`.staged`) or to the
        // dependency-cruiser case, which is not one of the twelve.
        if let Some(name) = file.strip_suffix(".json")
            && !name.contains('.')
        {
            found.push(name.to_owned());
        }
    }
    found.sort();
    assert_eq!(found, TWELVE);
    Ok(())
}

#[test]
fn the_expected_findings_are_valid_against_the_schema() -> Test {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-findings-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    for entry in fs::read_dir(repo_root().join("tests/expect/shop"))? {
        let path = entry?.path();
        let document: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
        if document.get("stderr").is_some() {
            // A contract refused before any rule runs has a diagnostic, not a findings document.
            continue;
        }
        assert!(
            validator.is_valid(&document),
            "{} is not valid",
            path.display()
        );
    }
    Ok(())
}

#[test]
fn each_fix_is_named_by_the_finding_it_answers() -> Test {
    for name in TWELVE {
        let case = Case::load("shop-violations", name)?;
        let paths: Vec<String> = case
            .ops("fix")
            .iter()
            .filter_map(|op| op.get("path")?.as_str().map(str::to_owned))
            .collect();
        if paths.is_empty() {
            // The commit message: the fix is a new message, and the finding says how to write it.
            assert_eq!(case.text("mode"), Some("commit-msg"), "{name} has no fix");
            continue;
        }
        let report: Value = serde_json::from_str(&expected(name)?)?;
        if let Some(stderr) = report.get("stderr").and_then(Value::as_str) {
            assert!(
                stderr.contains("= fix: remove the waiver"),
                "{name}: {stderr}"
            );
            continue;
        }
        let findings = report
            .get("findings")
            .and_then(Value::as_array)
            .ok_or("findings")?;
        let named = findings.iter().any(|f| {
            f.get("severity").and_then(Value::as_str) != Some("info")
                && ["path", "fix"].iter().any(|key| {
                    f.get(key)
                        .and_then(Value::as_str)
                        .is_some_and(|text| paths.iter().any(|path| text.contains(path.as_str())))
                })
        });
        assert!(
            named,
            "{name}: no finding names a file of the fix {paths:?}"
        );
    }
    Ok(())
}

#[test]
fn the_committed_tree_is_not_touched() -> Test {
    let before = support::tree(&pristine())?;
    run_case("missing-readme")?;
    run_case("committed-env-file")?;
    assert_eq!(support::tree(&pristine())?, before);
    Ok(())
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            ["", ".exe", ".cmd", ".bat"]
                .iter()
                .any(|extension| dir.join(format!("{tool}{extension}")).is_file())
        })
    })
}

/// Imports between apps are finer than manifests: a delegate rule on dependency-cruiser. The
/// secret scan of the layer `base` runs with it (`--delegates` starts every delegate rule).
#[test]
fn an_import_between_apps_is_found_by_dependency_cruiser() -> Test {
    let required = std::env::var_os("CODEBASE_REQUIRE_DELEGATE_TOOLS").is_some();
    for tool in ["depcruise", "gitleaks"] {
        if !on_path(tool) {
            assert!(
                !required,
                "`{tool}` is not on the PATH and CODEBASE_REQUIRE_DELEGATE_TOOLS is set"
            );
            eprintln!(
                "SKIPPED: `{tool}` is not on the PATH, the import rules of the shop are not exercised"
            );
            return Ok(());
        }
    }
    let case = Case::load("shop-delegates", "imports-between-apps")?;
    let Copy {
        scratch: _scratch,
        dir,
    } = copy_example("shop", "imports")?;
    let green = check(&dir, &["--delegates"])?;
    assert_eq!(code(&green), 0, "{}\n{}", out(&green), err(&green));

    apply(&dir, &pristine(), &case.ops("break"))?;
    stage(&dir)?;
    let output = check(&dir, &["--delegates"])?;
    assert_eq!(
        i64::from(code(&output)),
        case.exit(),
        "{}\n{}",
        out(&output),
        err(&output)
    );
    assert_eq!(out(&output), expected("imports-between-apps.delegate")?);

    apply(&dir, &pristine(), &case.ops("fix"))?;
    stage(&dir)?;
    let output = check(&dir, &["--delegates"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}
