//! MIS-0040, milestone J1: the SARIF output stays within the limits GitHub's code scanning sets
//! for an uploaded file (`research/github-reporting-limits.md`, F5), names its category (F7) and
//! gives each result a fingerprint by the rule of `docs/ci.md`.
//!
//! Every output is validated against the official SARIF 2.1.0 schema, vendored under
//! `tests/fixtures/sarif/`. The fingerprints are recomputed here from the rule, with `sha2`, not
//! read back from the code.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_model::Finding;
use codebase_model::contract::Severity;
use codebase_report::{
    DEFAULT_SARIF_CATEGORY, SARIF_MAX_BYTES, SARIF_MAX_RESULTS, SarifLimit, codes, sarif_category,
    sarif_drop_line, to_sarif, to_sarif_with,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

type Test = Result<(), Box<dyn Error>>;

fn schema() -> Result<Value, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/sarif/sarif-schema-2.1.0.json");
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

/// Parses `text`, checks it against the SARIF 2.1.0 schema and that it has exactly one run.
fn valid(text: &str) -> Result<Value, Box<dyn Error>> {
    let document: Value = serde_json::from_str(text)?;
    let validator = jsonschema::validator_for(&schema()?)?;
    let errors: Vec<String> = validator
        .iter_errors(&document)
        .take(5)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "not valid SARIF 2.1.0: {errors:#?}");
    let runs = document
        .get("runs")
        .and_then(Value::as_array)
        .ok_or("runs")?;
    assert_eq!(runs.len(), 1, "exactly one run");
    Ok(document)
}

fn results(document: &Value) -> Result<&Vec<Value>, Box<dyn Error>> {
    Ok(document
        .pointer("/runs/0/results")
        .and_then(Value::as_array)
        .ok_or("runs[0].results")?)
}

fn fingerprint_of(result: &Value) -> Result<String, Box<dyn Error>> {
    let prints = result
        .get("partialFingerprints")
        .and_then(Value::as_object)
        .ok_or("partialFingerprints")?;
    assert_eq!(
        prints.keys().collect::<Vec<_>>(),
        vec!["codebaseFinding/v1"],
        "one key, and never `primaryLocationLineHash`"
    );
    Ok(prints
        .get("codebaseFinding/v1")
        .and_then(Value::as_str)
        .ok_or("codebaseFinding/v1")?
        .to_owned())
}

/// The fingerprints of the results of `findings`, in order.
fn fingerprints(findings: &[Finding]) -> Result<Vec<String>, Box<dyn Error>> {
    let document = valid(&to_sarif(findings))?;
    results(&document)?.iter().map(fingerprint_of).collect()
}

/// The rule of `docs/ci.md`, written again: SHA-256 of the rule, the code, the project, the
/// path, the message and the occurrence, separated by NUL bytes, in lowercase hex.
fn expected_fingerprint(finding: &Finding, occurrence: usize) -> String {
    let text = [
        finding.rule.as_str(),
        finding.code.as_str(),
        finding.project.as_deref().unwrap_or(""),
        finding.path.as_deref().unwrap_or(""),
        finding.message.as_str(),
        &occurrence.to_string(),
    ]
    .join("\0");
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn finding(rule: &str, severity: Severity, message: &str) -> Finding {
    Finding::new(rule, "CBK-0310", severity, message, "w", "f")
}

#[test]
fn the_category_is_codebase_check_by_default() -> Test {
    assert_eq!(DEFAULT_SARIF_CATEGORY, "codebase/check");
    let document = valid(&to_sarif(&[finding("r", Severity::Error, "m")]))?;
    assert_eq!(
        document.pointer("/runs/0/automationDetails/id"),
        Some(&Value::from("codebase/check/"))
    );
    Ok(())
}

#[test]
fn the_category_follows_the_option() -> Test {
    let sarif = to_sarif_with(&[finding("r", Severity::Error, "m")], "lint/web.app_2");
    let document = valid(&sarif.text)?;
    assert_eq!(
        document.pointer("/runs/0/automationDetails/id"),
        Some(&Value::from("lint/web.app_2/"))
    );
    Ok(())
}

#[test]
fn a_category_is_checked() {
    for good in ["codebase/check", "a", "A-z_0.9/x", &"c".repeat(100)] {
        assert_eq!(sarif_category(good).ok(), Some(good), "{good}");
    }
    for bad in [
        "",
        "/lead",
        "trail/",
        "/",
        "white space",
        "a?b",
        "a\\b",
        "é",
        "a:b",
        &"c".repeat(101),
    ] {
        let error = sarif_category(bad).err();
        assert!(
            error
                .as_deref()
                .is_some_and(|text| text.contains(codes::SARIF_CATEGORY)),
            "`{bad}` is refused with the code: {error:?}"
        );
    }
}

#[test]
fn a_fingerprint_is_the_documented_hash() -> Test {
    let one = Finding::new(
        "required-files",
        "CBK-0310",
        Severity::Error,
        "`apps/web` is missing `README.md`",
        "every project of this kind has this file",
        "create it",
    )
    .in_project("apps/web")
    .at("apps/web/README.md", Some(3));
    let bare = finding("extends", Severity::Info, "nowhere");
    let found = fingerprints(&[bare.clone(), one.clone()])?;
    assert_eq!(
        found,
        vec![
            expected_fingerprint(&bare, 0),
            expected_fingerprint(&one, 0)
        ]
    );
    Ok(())
}

#[test]
fn a_fingerprint_does_not_depend_on_the_line() -> Test {
    let at = |line| finding("r", Severity::Error, "m").at("a/b.txt", line);
    let before = fingerprints(&[at(Some(3))])?;
    assert_eq!(fingerprints(&[at(Some(40))])?, before);
    assert_eq!(fingerprints(&[at(None)])?, before);
    Ok(())
}

#[test]
fn a_fingerprint_changes_with_the_path_the_rule_the_code_the_project_and_the_message() -> Test {
    let base = finding("r", Severity::Error, "m").at("a/b.txt", Some(3));
    let reference = fingerprints(std::slice::from_ref(&base))?;
    let mut other_code = base.clone();
    other_code.code = "CBK-0311".to_owned();
    let variants = [
        finding("r", Severity::Error, "m").at("a/c.txt", Some(3)),
        finding("s", Severity::Error, "m").at("a/b.txt", Some(3)),
        finding("r", Severity::Error, "n").at("a/b.txt", Some(3)),
        base.clone().in_project("a"),
        other_code,
    ];
    for variant in variants {
        assert_ne!(
            fingerprints(std::slice::from_ref(&variant))?,
            reference,
            "{variant:?}"
        );
    }
    // The severity is not part of it: a warning that becomes an error keeps its alert.
    assert_eq!(
        fingerprints(&[finding("r", Severity::Warning, "m").at("a/b.txt", Some(3))])?,
        reference
    );
    Ok(())
}

#[test]
fn two_identical_findings_in_one_file_get_two_fingerprints() -> Test {
    let twin = finding("r", Severity::Error, "m").at("a/b.txt", Some(3));
    let other = finding("r", Severity::Error, "m").at("a/c.txt", Some(3));
    let found = fingerprints(&[twin.clone(), other.clone(), twin.clone()])?;
    assert_eq!(
        found,
        vec![
            expected_fingerprint(&twin, 0),
            expected_fingerprint(&other, 0),
            expected_fingerprint(&twin, 1),
        ]
    );
    Ok(())
}

#[test]
fn nothing_is_dropped_within_the_limits() -> Test {
    let findings = vec![finding("r", Severity::Error, "m"); 3];
    let sarif = to_sarif_with(&findings, DEFAULT_SARIF_CATEGORY);
    assert_eq!((sarif.total, sarif.dropped, sarif.limit), (3, 0, None));
    assert_eq!(sarif_drop_line(&sarif), None);
    let document = valid(&sarif.text)?;
    assert_eq!(document.pointer("/runs/0/properties"), None);
    assert_eq!(sarif.text, to_sarif(&findings));
    Ok(())
}

/// `warnings` warnings, then `errors` errors, then `notes` infos, in report order, each with
/// its own message.
fn mixed(warnings: usize, errors: usize, notes: usize, message_bytes: usize) -> Vec<Finding> {
    let pad = "x".repeat(message_bytes);
    let mut out = Vec::new();
    for (severity, count, rule) in [
        (Severity::Warning, warnings, "w"),
        (Severity::Error, errors, "e"),
        (Severity::Info, notes, "n"),
    ] {
        for index in 0..count {
            out.push(finding(rule, severity, &format!("{rule}{index} {pad}")));
        }
    }
    out
}

fn levels(document: &Value) -> Result<Vec<String>, Box<dyn Error>> {
    results(document)?
        .iter()
        .map(|result| {
            Ok(result
                .get("level")
                .and_then(Value::as_str)
                .ok_or("level")?
                .to_owned())
        })
        .collect()
}

#[test]
fn past_25000_results_the_errors_are_kept_first() -> Test {
    assert_eq!(SARIF_MAX_RESULTS, 25_000);
    // 20,000 warnings come first in the report, then 5,000 errors and 1 info: the info and
    // nothing else is dropped. Then with one more warning, the last warning goes instead.
    let findings = mixed(20_000, 5_000, 1, 0);
    let sarif = to_sarif_with(&findings, DEFAULT_SARIF_CATEGORY);
    assert_eq!(
        (sarif.total, sarif.dropped, sarif.limit),
        (25_001, 1, Some(SarifLimit::Results))
    );
    let document = valid(&sarif.text)?;
    let found = levels(&document)?;
    assert_eq!(found.len(), 25_000);
    assert!(!found.iter().any(|level| level == "note"));

    let findings = mixed(20_001, 5_000, 0, 0);
    let sarif = to_sarif_with(&findings, DEFAULT_SARIF_CATEGORY);
    assert_eq!((sarif.total, sarif.dropped), (25_001, 1));
    let document = valid(&sarif.text)?;
    let found = levels(&document)?;
    assert_eq!(found.len(), 25_000);
    assert_eq!(
        found.iter().filter(|level| *level == "error").count(),
        5_000
    );
    // The kept results stay in report order: the 20,000 first warnings, then the errors.
    assert!(found.iter().take(20_000).all(|level| level == "warning"));
    let last_warning = results(&document)?
        .get(19_999)
        .and_then(|result| result.pointer("/message/text"))
        .and_then(Value::as_str)
        .ok_or("the last kept warning")?;
    assert_eq!(last_warning, "w19999 ");
    assert_eq!(
        document.pointer("/runs/0/properties"),
        Some(&serde_json::json!({ "codebaseDropped": 1, "codebaseTotal": 25_001 }))
    );
    assert_eq!(
        sarif_drop_line(&sarif).as_deref(),
        Some(
            "codebase: warning[CBK-0540]: the SARIF output keeps 25000 of 25001 results, 1 dropped: GitHub code scanning takes at most 25000 results per run; the errors were kept first, then the warnings, then the notes; see docs/ci.md"
        )
    );
    // The fingerprints are those of the whole report: dropping does not renumber them.
    let first = results(&document)?
        .first()
        .ok_or("a result")
        .and_then(|result| fingerprint_of(result).map_err(|_| "fingerprint"))?;
    assert_eq!(
        first,
        expected_fingerprint(findings.first().ok_or("a finding")?, 0)
    );
    Ok(())
}

#[test]
fn past_10000000_bytes_the_file_is_cut_to_the_limit() -> Test {
    assert_eq!(SARIF_MAX_BYTES, 10_000_000);
    // 400 warnings then 400 errors of 16 KB each: about 13 MB of messages.
    let message_bytes = 16_000;
    let findings = mixed(400, 400, 0, message_bytes);
    let sarif = to_sarif_with(&findings, DEFAULT_SARIF_CATEGORY);
    assert!(
        sarif.text.len() <= SARIF_MAX_BYTES,
        "{} bytes",
        sarif.text.len()
    );
    // As many results as fit: one more would not.
    assert!(
        sarif.text.len() + message_bytes > SARIF_MAX_BYTES,
        "{} bytes is not the most that fits",
        sarif.text.len()
    );
    let document = valid(&sarif.text)?;
    let found = levels(&document)?;
    assert_eq!(sarif.total, 800);
    assert_eq!(sarif.limit, Some(SarifLimit::Bytes));
    assert_eq!(sarif.dropped, 800 - found.len());
    assert!(sarif.dropped > 0);
    assert_eq!(found.iter().filter(|level| *level == "error").count(), 400);
    assert_eq!(
        document.pointer("/runs/0/properties/codebaseDropped"),
        Some(&Value::from(sarif.dropped))
    );
    assert_eq!(
        document.pointer("/runs/0/properties/codebaseTotal"),
        Some(&Value::from(800))
    );
    let line = sarif_drop_line(&sarif).ok_or("a drop line")?;
    assert!(line.contains("CBK-0540"), "{line}");
    assert!(line.contains("10000000 bytes"), "{line}");
    assert!(
        line.contains(&format!("{} dropped", sarif.dropped)),
        "{line}"
    );
    Ok(())
}

#[test]
fn the_rules_of_a_cut_run_are_those_of_its_results() -> Test {
    let findings = mixed(25_000, 1, 0, 0);
    let document = valid(&to_sarif_with(&findings, DEFAULT_SARIF_CATEGORY).text)?;
    let rules = document
        .pointer("/runs/0/tool/driver/rules")
        .and_then(Value::as_array)
        .ok_or("rules")?;
    let ids: Vec<_> = rules.iter().filter_map(|rule| rule.get("id")).collect();
    assert_eq!(ids, vec!["e", "w"]);
    for result in results(&document)? {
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
fn the_same_findings_give_the_same_bytes() {
    let small = mixed(3, 2, 1, 0);
    assert_eq!(to_sarif(&small), to_sarif(&small));
    let big = mixed(20_001, 5_000, 0, 0);
    let one = to_sarif_with(&big, "a/b");
    let two = to_sarif_with(&big, "a/b");
    assert!(one.text == two.text, "the cut output is the same bytes");
    assert!(!one.text.contains('\r'));
    assert!(one.text.ends_with('\n'));
}
