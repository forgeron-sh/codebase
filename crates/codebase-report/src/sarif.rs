//! The SARIF 2.1.0 form (MIS-0040 stub).

use std::collections::BTreeMap;

use codebase_model::Finding;
use codebase_model::contract::Severity;

/// The location of the JSON Schema SARIF 2.1.0 declares itself with.
const SARIF_SCHEMA: &str =
    "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json";

/// A path as the URI reference SARIF wants: every byte that is not unreserved (RFC 3986) or `/`
/// is written `%XX`.
fn uri_of(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn sarif_level(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "note",
    }
}

fn sarif_result(finding: &Finding, rule_index: usize) -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let mut properties = Map::new();
    properties.insert("code".to_owned(), json!(finding.code));
    properties.insert("fix".to_owned(), json!(finding.fix));
    properties.insert("why".to_owned(), json!(finding.why));
    if let Some(project) = &finding.project {
        properties.insert("project".to_owned(), json!(project));
    }
    if let Some(detail) = &finding.detail {
        properties.insert("detail".to_owned(), json!(detail));
    }
    let mut result = Map::new();
    result.insert("level".to_owned(), json!(sarif_level(finding.severity)));
    result.insert("message".to_owned(), json!({ "text": finding.message }));
    result.insert("properties".to_owned(), Value::Object(properties));
    result.insert("ruleId".to_owned(), json!(finding.rule));
    result.insert("ruleIndex".to_owned(), json!(rule_index));
    if let Some(path) = &finding.path {
        let mut physical = Map::new();
        physical.insert(
            "artifactLocation".to_owned(),
            json!({ "uri": uri_of(path), "uriBaseId": "%SRCROOT%" }),
        );
        if let Some(line) = finding.line {
            physical.insert("region".to_owned(), json!({ "startLine": line }));
        }
        result.insert(
            "locations".to_owned(),
            json!([{ "physicalLocation": Value::Object(physical) }]),
        );
    }
    Value::Object(result)
}

/// The SARIF 2.1.0 form, for code scanning (design/08): one run, one result per finding in the
/// order given, the rules of the findings sorted by id in `tool.driver.rules`. Locations are
/// relative to `%SRCROOT%`. Two-space indentation and a final newline.
#[must_use]
pub fn to_sarif(findings: &[Finding]) -> String {
    use serde_json::json;
    let mut rules: BTreeMap<&str, &Finding> = BTreeMap::new();
    for finding in findings {
        rules.entry(finding.rule.as_str()).or_insert(finding);
    }
    let index: BTreeMap<&str, usize> = rules
        .keys()
        .enumerate()
        .map(|(position, id)| (*id, position))
        .collect();
    let descriptors: Vec<_> = rules
        .iter()
        .map(|(id, finding)| {
            json!({
                "helpUri": finding.docs,
                "id": id,
                "shortDescription": { "text": finding.why },
            })
        })
        .collect();
    let results: Vec<_> = findings
        .iter()
        .map(|finding| {
            sarif_result(
                finding,
                index.get(finding.rule.as_str()).copied().unwrap_or(0),
            )
        })
        .collect();
    let document = json!({
        "$schema": SARIF_SCHEMA,
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "codebase",
                "informationUri": "https://docs.codebase.invalid/",
                "rules": descriptors,
            } },
            "results": results,
        }],
    });
    serde_json::to_string_pretty(&document).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The category of `codebase check` when `--sarif-category` is not given.
pub const DEFAULT_SARIF_CATEGORY: &str = "codebase/check";
/// Results per run.
pub const SARIF_MAX_RESULTS: usize = 25_000;
/// Bytes of the file.
pub const SARIF_MAX_BYTES: usize = 10_000_000;

/// The limit that made results be dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SarifLimit {
    Results,
    Bytes,
}

/// A SARIF file and what was dropped from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sarif {
    pub text: String,
    pub total: usize,
    pub dropped: usize,
    pub limit: Option<SarifLimit>,
}

/// Stub.
#[must_use]
pub fn to_sarif_with(findings: &[Finding], _category: &str) -> Sarif {
    Sarif {
        text: to_sarif(findings),
        total: findings.len(),
        dropped: 0,
        limit: None,
    }
}

/// Stub.
///
/// # Errors
///
/// Never yet.
pub fn sarif_category(text: &str) -> Result<&str, String> {
    Ok(text)
}

/// Stub.
#[must_use]
pub fn sarif_drop_line(_sarif: &Sarif) -> Option<String> {
    None
}
