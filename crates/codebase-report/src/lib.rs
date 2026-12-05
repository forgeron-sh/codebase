//! Findings rendered for people and for programs: a text form in the error standard of
//! DEC-0039 (design/10 section 4), the JSON form `codebase-findings/1`, SARIF 2.1.0 and GitHub
//! workflow commands. The output is the
//! same bytes on every operating system: findings arrive sorted, paths use `/`, and nothing
//! depends on the clock or the locale.

use codebase_model::Finding;
use codebase_model::contract::Severity;
use schemars::JsonSchema;
use serde::Serialize;

mod flaky;
pub use flaky::{ANNOTATIONS_SHOWN, Flaky, flaky_to_github};

mod checks;
pub use checks::{
    ANNOTATION_MESSAGE_MAX_BYTES, ANNOTATION_TITLE_MAX_CHARS, ANNOTATIONS_PER_REQUEST, Annotation,
    Batch, CHECK_RUN_NAME, CheckRun, Conclusion, OUTPUT_TEXT_MAX_CHARS, check_run,
};

pub mod steps;
mod width;

mod sarif;
pub use sarif::{
    DEFAULT_SARIF_CATEGORY, SARIF_MAX_BYTES, SARIF_MAX_RESULTS, Sarif, SarifLimit, sarif_category,
    sarif_drop_line, to_sarif, to_sarif_with,
};

/// The error codes of this crate (MIS-0040), described in `docs/ci.md`.
pub mod codes {
    /// The SARIF output passed a limit of GitHub code scanning: results were dropped.
    pub const SARIF_LIMIT: &str = "CBK-0540";
    /// A `--sarif-category` that is not a category.
    pub const SARIF_CATEGORY: &str = "CBK-0541";
    /// `codebase run --report-md`: the file cannot be opened or written (MIS-0052), described
    /// in `docs/run.md`.
    pub const REPORT_MD: &str = "CBK-0552";
}

/// The value of the `schema` field of the JSON form.
pub const FINDINGS_SCHEMA: &str = "codebase-findings/1";

/// The counts of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    /// Findings an active waiver switched off.
    pub waived: usize,
    /// Distinct rules that ran.
    pub rules: usize,
}

impl Summary {
    /// Counts `findings`.
    #[must_use]
    pub fn of(findings: &[Finding], waived: usize, rules: usize) -> Self {
        let count = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
        Self {
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
            infos: count(Severity::Info),
            waived,
            rules,
        }
    }
}

/// The JSON form of a run.
#[derive(Serialize, JsonSchema)]
#[schemars(
    title = "codebase findings, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-findings-1.json")
)]
struct Document<'a> {
    /// Always `codebase-findings/1`.
    #[schemars(extend("const" = "codebase-findings/1"))]
    schema: &'static str,
    summary: Summary,
    /// In the order of the report: by project (none first), file, line, rule, message.
    findings: std::borrow::Cow<'a, [Finding]>,
}

/// The JSON form: two-space indentation, a final newline, keys in the order of the types.
#[must_use]
pub fn to_json(findings: &[Finding], waived: usize, rules: usize) -> String {
    let document = Document {
        schema: FINDINGS_SCHEMA,
        summary: Summary::of(findings, waived, rules),
        findings: std::borrow::Cow::Borrowed(findings),
    };
    serde_json::to_string_pretty(&document).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The JSON Schema (2020-12) of [`to_json`], with a final newline. It is committed at
/// `schema/codebase-findings-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Document<'static>);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}

fn label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// One finding in the error standard: the first line says what, then where, why, fix, docs.
///
/// ```text
/// error[CBK-0310]: `apps/web` is missing `README.md`
///   --> apps/web/README.md
///    = rule: required-files (project apps/web)
///    = why: every project of this kind has this file
///    = fix: create the file `apps/web/README.md`
///    = docs: https://docs.codebase.invalid/r/required-files
/// ```
#[must_use]
pub fn render_finding(finding: &Finding) -> String {
    let mut out = format!(
        "{}[{}]: {}\n",
        label(finding.severity),
        finding.code,
        finding.message
    );
    if let Some(path) = &finding.path {
        match finding.line {
            Some(line) => out.push_str(&format!("  --> {path}:{line}\n")),
            None => out.push_str(&format!("  --> {path}\n")),
        }
    }
    let project = finding
        .project
        .as_ref()
        .map_or_else(String::new, |p| format!(" (project {p})"));
    out.push_str(&format!("   = rule: {}{project}\n", finding.rule));
    out.push_str(&format!("   = why: {}\n", finding.why));
    out.push_str(&format!("   = fix: {}\n", finding.fix));
    out.push_str(&format!("   = docs: {}\n", finding.docs));
    if let Some(detail) = &finding.detail {
        // The lines of the detail line up under the first one.
        let mut lines = detail.lines();
        out.push_str(&format!(
            "   = detail: {}\n",
            lines.next().unwrap_or_default()
        ));
        for line in lines {
            out.push_str(&format!("             {line}\n"));
        }
    }
    out
}

/// The text form: each finding, then one line of totals.
#[must_use]
pub fn to_text(findings: &[Finding], waived: usize, rules: usize) -> String {
    let mut out = String::new();
    for finding in findings {
        out.push_str(&render_finding(finding));
        out.push('\n');
    }
    let summary = Summary::of(findings, waived, rules);
    let verdict = if summary.errors == 0 {
        "conform"
    } else {
        "not conform"
    };
    out.push_str(&format!(
        "{verdict}: {}, {}, {} · {}",
        plural(summary.errors, "error"),
        plural(summary.warnings, "warning"),
        plural(summary.infos, "info"),
        plural(summary.rules, "rule"),
    ));
    if summary.waived > 0 {
        out.push_str(&format!(" · {} waived", summary.waived));
    }
    out.push('\n');
    out
}

/// A value of a workflow command: `%`, CR and LF are escaped.
fn escape_data(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// A property of a workflow command: as data, and `:` and `,` too.
fn escape_property(text: &str) -> String {
    escape_data(text).replace(':', "%3A").replace(',', "%2C")
}

/// GitHub Actions workflow commands, one line per finding: `::error file=,line=,title=::message`
/// (`::warning` for a warning, `::notice` for an info). The message is the finding's, then its
/// fix. A step shows at most 10 errors and 10 warnings (design/08): the Checks API is the
/// channel for more. The output is empty when there is no finding.
#[must_use]
pub fn to_github(findings: &[Finding]) -> String {
    let mut out = String::new();
    for finding in findings {
        let command = match finding.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "notice",
        };
        let mut properties = Vec::new();
        if let Some(path) = &finding.path {
            properties.push(format!("file={}", escape_property(path)));
            if let Some(line) = finding.line {
                properties.push(format!("line={line}"));
            }
        }
        properties.push(format!(
            "title={}",
            escape_property(&format!("{} {}", finding.code, finding.rule))
        ));
        out.push_str(&format!(
            "::{command} {}::{}\n",
            properties.join(","),
            escape_data(&format!("{}\nfix: {}", finding.message, finding.fix))
        ));
    }
    out
}
