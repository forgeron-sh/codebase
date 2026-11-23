//! Milestone J1 acceptance check: the four output formats of a run, golden-tested.
//!
//! The expected outputs are the snapshots under `tests/snapshots/`. They were written by hand
//! from the specification (DEC-0039 for the text form, `schema/codebase-findings-1.json` for
//! the JSON form, SARIF 2.1.0 and the GitHub workflow commands for the other two) before the
//! code that renders them existed: they are not the output of the code. The SARIF output is
//! also validated against the official 2.1.0 JSON Schema, vendored under
//! `tests/fixtures/sarif/`.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_model::Finding;
use codebase_model::contract::Severity;
use codebase_report::{to_github, to_json, to_sarif, to_text};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

/// Five findings in the order of the report (project none first, then path, line, rule): one
/// with no place, one whose path needs escaping, one from a delegate tool with a `detail`,
/// one with a project and no line, one with a project and a line.
fn sample() -> Vec<Finding> {
    let mut delegated = Finding::new(
        "import-rules",
        "CBK-0350",
        Severity::Error,
        "`src/a.js` must not import `src/b.js` (no-cross)",
        "the rule `no-cross` of dependency-cruiser forbids it",
        "remove the import, or change `.dependency-cruiser.cjs` with the owner of the rule",
    )
    .at("src/a.js", Some(7));
    delegated.detail = Some("tool: dependency-cruiser\nrule: no-cross".to_owned());
    vec![
        Finding::new(
            "extends",
            "CBK-0341",
            Severity::Info,
            "`extends` is not resolved by this version",
            "the layers named by `extends` carry rules",
            "none yet",
        ),
        Finding::new(
            "forbids-env-files",
            "CBK-0311",
            Severity::Warning,
            "`docs/a b,c:d é.md` is a file this project must not have",
            "an env file is a secret waiting to be committed",
            "delete `docs/a b,c:d é.md`",
        )
        .at("docs/a b,c:d é.md", None),
        delegated,
        Finding::new(
            "required-files",
            "CBK-0310",
            Severity::Error,
            "`apps/web` is missing `README.md`",
            "every project of this kind has this file",
            "create the file `apps/web/README.md`",
        )
        .in_project("apps/web")
        .at("apps/web/README.md", None),
        Finding::new(
            "versions-exact",
            "CBK-0319",
            Severity::Warning,
            "`typescript` is `^5.4` in `packages/a` (100% of versions must be exact)",
            "a range lets two installs differ",
            "write `5.4.5`",
        )
        .in_project("packages/a")
        .at("packages/a/package.json", Some(12)),
    ]
}

#[test]
fn text_form() {
    insta::assert_snapshot!("text", to_text(&sample(), 1, 5));
}

#[test]
fn text_form_of_a_conform_run() {
    insta::assert_snapshot!("text_conform", to_text(&[], 0, 3));
}

#[test]
fn json_form() {
    insta::assert_snapshot!("json", to_json(&sample(), 1, 5));
}

#[test]
fn sarif_form() {
    insta::assert_snapshot!("sarif", to_sarif(&sample()));
}

#[test]
fn github_form() {
    insta::assert_snapshot!("github", to_github(&sample()));
}

fn schema() -> Result<Value, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/sarif/sarif-schema-2.1.0.json");
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

fn assert_valid_sarif(text: &str) -> Test {
    let document: Value = serde_json::from_str(text)?;
    let validator = jsonschema::validator_for(&schema()?)?;
    let errors: Vec<String> = validator
        .iter_errors(&document)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "not valid SARIF 2.1.0: {errors:#?}");
    Ok(())
}

#[test]
fn the_sarif_output_validates_against_the_official_schema() -> Test {
    assert_valid_sarif(&to_sarif(&sample()))
}

#[test]
fn the_sarif_output_of_an_empty_run_validates() -> Test {
    let text = to_sarif(&[]);
    assert_valid_sarif(&text)?;
    let document: Value = serde_json::from_str(&text)?;
    let results = document
        .pointer("/runs/0/results")
        .and_then(Value::as_array)
        .ok_or("runs[0].results is an array")?;
    assert!(results.is_empty());
    Ok(())
}

#[test]
fn the_schema_rejects_what_it_should() -> Test {
    // The validation above is only worth something if the schema bites.
    let validator = jsonschema::validator_for(&schema()?)?;
    let broken: Value = serde_json::from_str(r#"{"version": "2.0.0", "runs": [{}]}"#)?;
    assert!(!validator.is_valid(&broken));
    Ok(())
}

#[test]
fn sarif_results_point_into_the_rules_of_the_driver() -> Test {
    let document: Value = serde_json::from_str(&to_sarif(&sample()))?;
    let rules = document
        .pointer("/runs/0/tool/driver/rules")
        .and_then(Value::as_array)
        .ok_or("rules")?;
    let results = document
        .pointer("/runs/0/results")
        .and_then(Value::as_array)
        .ok_or("results")?;
    assert_eq!(results.len(), 5);
    for result in results {
        let index = result
            .get("ruleIndex")
            .and_then(Value::as_u64)
            .ok_or("ruleIndex")?;
        let rule = rules
            .get(usize::try_from(index)?)
            .ok_or("a rule at the index")?;
        assert_eq!(rule.get("id"), result.get("ruleId"));
    }
    Ok(())
}

#[test]
fn github_commands_are_escaped() {
    let mut finding = Finding::new(
        "r",
        "CBK-0300",
        Severity::Error,
        "100% of\r\nlines: a, b",
        "why",
        "fix",
    )
    .at("a,b:c%d\ne.txt", Some(3));
    finding.detail = Some("not part of the annotation".to_owned());
    let out = to_github(&[finding]);
    assert_eq!(
        out,
        "::error file=a%2Cb%3Ac%25d%0Ae.txt,line=3,title=CBK-0300 r::100%25 of%0D%0Alines: a, b%0Afix: fix\n"
    );
}

#[test]
fn the_formats_are_the_same_bytes_everywhere() {
    for rendered in [
        to_text(&sample(), 1, 5),
        to_json(&sample(), 1, 5),
        to_sarif(&sample()),
        to_github(&sample()),
    ] {
        assert!(!rendered.contains('\r'), "no carriage return: {rendered}");
        assert!(rendered.ends_with('\n'));
    }
}

#[test]
fn the_json_schema_describes_detail() -> Test {
    let committed = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/codebase-findings-1.json"),
    )?;
    assert_eq!(
        committed,
        codebase_report::json_schema(),
        "regenerate with `cargo run -p codebase-report --example generate-findings-schema`"
    );
    assert!(committed.contains("\"detail\""));
    Ok(())
}
