//! The SARIF 2.1.0 form, for GitHub code scanning (design/08 section 5.1), within the limits
//! GitHub sets for an uploaded file (`research/github-reporting-limits.md`, F5; `docs/ci.md`).
//!
//! - One run, whose `automationDetails.id` is `<category>/` (F7: the category is everything up
//!   to the last `/`).
//! - Every result has `partialFingerprints` with one key, `codebaseFinding/v1`, for Codebase's
//!   own use: the lowercase hex SHA-256 of the rule, the code, the project (empty when none),
//!   the path (empty when none), the message and the occurrence of that same tuple among the
//!   findings in report order (0, 1, 2...), separated by NUL bytes. The line is not part of it:
//!   a finding that moves keeps its fingerprint, two identical findings in one file get two.
//!   Code scanning only uses `primaryLocationLineHash` (F6), which it computes itself when the
//!   key is absent; Codebase never writes that key.
//! - At most [`SARIF_MAX_RESULTS`] results and [`SARIF_MAX_BYTES`] bytes. The file is written
//!   with two-space indentation when that fits, else without indentation; when even that does
//!   not fit, results are dropped: kept by severity (error, warning, note), then in report
//!   order, and the run's `properties` say how many were dropped of how many.
//!
//! The rules per run (at most one per result), the locations per result (at most one) and the
//! tags (none) stay within the other limits of F5 by construction.

use std::collections::{BTreeMap, HashMap};

use codebase_model::Finding;
use codebase_model::contract::Severity;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::codes;

/// The category of `codebase check` when `--sarif-category` is not given.
pub const DEFAULT_SARIF_CATEGORY: &str = "codebase/check";

/// Results per run that GitHub code scanning accepts (F5).
pub const SARIF_MAX_RESULTS: usize = 25_000;

/// Bytes of the file, uncompressed: stricter than the 10 MB gzipped GitHub accepts (F5), so no
/// compression is needed to know that a file fits.
pub const SARIF_MAX_BYTES: usize = 10_000_000;

/// The longest category.
const CATEGORY_MAX: usize = 100;

/// The key of the fingerprint.
const FINGERPRINT_KEY: &str = "codebaseFinding/v1";

/// The limit that made results be dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SarifLimit {
    /// [`SARIF_MAX_RESULTS`].
    Results,
    /// [`SARIF_MAX_BYTES`].
    Bytes,
}

/// A SARIF file and what was dropped from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sarif {
    /// The file, with a final newline.
    pub text: String,
    /// The findings given.
    pub total: usize,
    /// The findings that have no result in the file.
    pub dropped: usize,
    /// The limit that dropped them, when some were.
    pub limit: Option<SarifLimit>,
}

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

/// The order in which results are kept when some must be dropped.
fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    }
}

/// The fingerprint of `finding`, the `occurrence`-th of its tuple in the report (module doc).
fn fingerprint(finding: &Finding, occurrence: usize) -> String {
    let mut hasher = Sha256::new();
    let occurrence = occurrence.to_string();
    let parts = [
        finding.rule.as_str(),
        finding.code.as_str(),
        finding.project.as_deref().unwrap_or(""),
        finding.path.as_deref().unwrap_or(""),
        finding.message.as_str(),
        occurrence.as_str(),
    ];
    for (position, part) in parts.iter().enumerate() {
        if position > 0 {
            hasher.update([0_u8]);
        }
        hasher.update(part.as_bytes());
    }
    let mut out = String::with_capacity(64);
    for byte in hasher.finalize().iter() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The fingerprint of every finding, in order.
fn fingerprints(findings: &[Finding]) -> Vec<String> {
    let mut seen: HashMap<[&str; 5], usize> = HashMap::new();
    findings
        .iter()
        .map(|finding| {
            let key = [
                finding.rule.as_str(),
                finding.code.as_str(),
                finding.project.as_deref().unwrap_or(""),
                finding.path.as_deref().unwrap_or(""),
                finding.message.as_str(),
            ];
            let count = seen.entry(key).or_insert(0);
            let occurrence = *count;
            *count += 1;
            fingerprint(finding, occurrence)
        })
        .collect()
}

/// The result of `finding`, without its `ruleIndex`.
fn sarif_result(finding: &Finding, fingerprint: &str) -> Map<String, Value> {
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
    result.insert(
        "partialFingerprints".to_owned(),
        json!({ FINGERPRINT_KEY: fingerprint }),
    );
    result.insert("properties".to_owned(), Value::Object(properties));
    result.insert("ruleId".to_owned(), json!(finding.rule));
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
    result
}

/// The document of the findings at `kept` (indexes into `findings`, in report order).
fn document(
    findings: &[Finding],
    results: &[Map<String, Value>],
    kept: &[usize],
    category: &str,
) -> Value {
    let mut rules: BTreeMap<&str, &Finding> = BTreeMap::new();
    for finding in kept.iter().filter_map(|&at| findings.get(at)) {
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
    let mut kept_results = Vec::with_capacity(kept.len());
    for &at in kept {
        if let (Some(finding), Some(result)) = (findings.get(at), results.get(at)) {
            let mut result = result.clone();
            result.insert(
                "ruleIndex".to_owned(),
                json!(index.get(finding.rule.as_str()).copied().unwrap_or(0)),
            );
            kept_results.push(Value::Object(result));
        }
    }
    let mut run = Map::new();
    run.insert(
        "automationDetails".to_owned(),
        json!({ "id": format!("{category}/") }),
    );
    let dropped = findings.len().saturating_sub(kept.len());
    if dropped > 0 {
        run.insert(
            "properties".to_owned(),
            json!({ "codebaseDropped": dropped, "codebaseTotal": findings.len() }),
        );
    }
    run.insert("results".to_owned(), Value::Array(kept_results));
    run.insert(
        "tool".to_owned(),
        json!({ "driver": {
            "name": "codebase",
            "informationUri": "https://docs.codebase.invalid/",
            "rules": descriptors,
        } }),
    );
    json!({
        "$schema": SARIF_SCHEMA,
        "version": "2.1.0",
        "runs": [Value::Object(run)],
    })
}

fn pretty(document: &Value) -> String {
    serde_json::to_string_pretty(document).map_or_else(|_| String::new(), |text| text + "\n")
}

fn compact(document: &Value) -> String {
    serde_json::to_string(document).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The SARIF 2.1.0 form of the findings, in category [`DEFAULT_SARIF_CATEGORY`]: one run, one
/// result per finding in the order given (unless a limit drops some, [`to_sarif_with`]), the
/// rules of the results sorted by id in `tool.driver.rules`. Locations are relative to
/// `%SRCROOT%`. Two-space indentation and a final newline.
#[must_use]
pub fn to_sarif(findings: &[Finding]) -> String {
    to_sarif_with(findings, DEFAULT_SARIF_CATEGORY).text
}

/// The SARIF form in `category` (already checked by [`sarif_category`]), within the limits of
/// GitHub code scanning: see the module documentation. The same findings give the same bytes.
#[must_use]
pub fn to_sarif_with(findings: &[Finding], category: &str) -> Sarif {
    let prints = fingerprints(findings);
    let results: Vec<Map<String, Value>> = findings
        .iter()
        .zip(&prints)
        .map(|(finding, print)| sarif_result(finding, print))
        .collect();
    let total = findings.len();
    // The findings in the order they are kept: by severity, then in report order.
    let mut priority: Vec<usize> = (0..total).collect();
    priority.sort_by_key(|&at| (findings.get(at).map_or(u8::MAX, |f| rank(f.severity)), at));
    let kept_of = |count: usize| {
        let mut kept: Vec<usize> = priority.iter().take(count).copied().collect();
        kept.sort_unstable();
        kept
    };

    let mut limit = None;
    let mut count = total;
    if count > SARIF_MAX_RESULTS {
        count = SARIF_MAX_RESULTS;
        limit = Some(SarifLimit::Results);
    }
    let kept = kept_of(count);
    let whole = document(findings, &results, &kept, category);
    let text = pretty(&whole);
    if text.len() <= SARIF_MAX_BYTES {
        return Sarif {
            text,
            total,
            dropped: total - count,
            limit,
        };
    }
    let text = compact(&whole);
    if text.len() <= SARIF_MAX_BYTES {
        return Sarif {
            text,
            total,
            dropped: total - count,
            limit,
        };
    }
    // The most results that fit, without indentation: a binary search over the prefixes of the
    // priority order (a file with fewer results is never larger).
    let fits = |count: usize| {
        let text = compact(&document(findings, &results, &kept_of(count), category));
        (text.len() <= SARIF_MAX_BYTES).then_some(text)
    };
    let (mut low, mut high) = (0, count);
    let mut best = fits(0).unwrap_or_default();
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        match fits(middle) {
            Some(text) => {
                low = middle;
                best = text;
            }
            None => high = middle - 1,
        }
    }
    Sarif {
        text: best,
        total,
        dropped: total - low,
        limit: Some(SarifLimit::Bytes),
    }
}

/// `category` when it can name a SARIF category: letters, digits, `-`, `_`, `.` and `/`, 1 to
/// 100 characters, not starting or ending with `/`.
///
/// # Errors
///
/// The text of a usage error, with its code ([`codes::SARIF_CATEGORY`]).
pub fn sarif_category(category: &str) -> Result<&str, String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    let valid = !category.is_empty()
        && category.len() <= CATEGORY_MAX
        && category.chars().all(allowed)
        && !category.starts_with('/')
        && !category.ends_with('/');
    if valid {
        Ok(category)
    } else {
        Err(format!(
            "[{}] `{}` is not a SARIF category: write 1 to {CATEGORY_MAX} letters, digits, `-`, `_`, `.` or `/`, not starting or ending with `/` (docs/ci.md)",
            codes::SARIF_CATEGORY,
            category.escape_default()
        ))
    }
}

/// The line `codebase check` writes on standard error when results were dropped, `None` when
/// none were.
#[must_use]
pub fn sarif_drop_line(sarif: &Sarif) -> Option<String> {
    let limit = sarif.limit?;
    if sarif.dropped == 0 {
        return None;
    }
    let why = match limit {
        SarifLimit::Results => {
            format!("GitHub code scanning takes at most {SARIF_MAX_RESULTS} results per run")
        }
        SarifLimit::Bytes => format!(
            "Codebase keeps the file within {SARIF_MAX_BYTES} bytes, under the 10 MB gzipped GitHub code scanning takes"
        ),
    };
    Some(format!(
        "codebase: warning[{}]: the SARIF output keeps {} of {} results, {} dropped: {why}; the errors were kept first, then the warnings, then the notes; see docs/ci.md",
        codes::SARIF_LIMIT,
        sarif.total - sarif.dropped,
        sarif.total,
        sarif.dropped,
    ))
}
