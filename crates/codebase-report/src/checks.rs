//! The payloads of a check run of the GitHub Checks API (design/08 section 5.1), from the
//! findings: the facts are those of `research/github-reporting-limits.md` (F1, F3).
//!
//! - The check run is created `in_progress`, with its title and summary and no annotation.
//! - The findings with a path become annotations, in report order, in batches of at most
//!   [`ANNOTATIONS_PER_REQUEST`]: one `PATCH` per batch, the last one `completed` with the
//!   conclusion. With no annotation there is one `PATCH`, the completion.
//! - The findings with no path cannot be annotations: the summary lists them.
//! - Every text field is cut to its limit on a character boundary, with a final `…`.
//!
//! Pure: no I/O, no token. The bodies are JSON text the client sends as they are.

use codebase_model::Finding;
use codebase_model::contract::Severity;
use serde_json::{Map, Value, json};

use crate::{Summary, label, plural};

/// The name of the check run.
pub const CHECK_RUN_NAME: &str = "codebase check";

/// Annotations per request (F1).
pub const ANNOTATIONS_PER_REQUEST: usize = 50;

/// Characters of an annotation's `title` (F3).
pub const ANNOTATION_TITLE_MAX_CHARS: usize = 255;

/// Bytes of an annotation's `message` and `raw_details`: F3 says 64 KB, counted in bytes; the
/// smaller reading of it, so that the value holds whichever GitHub means.
pub const ANNOTATION_MESSAGE_MAX_BYTES: usize = 64_000;

/// Characters of `output.summary` and `output.text` (F3).
pub const OUTPUT_TEXT_MAX_CHARS: usize = 65_535;

/// The marker that ends a cut text.
const MARKER: char = '…';

/// The conclusion of a check run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conclusion {
    /// No finding.
    Success,
    /// Warnings or infos, no error.
    Neutral,
    /// At least one error.
    Failure,
}

impl Conclusion {
    /// The value of the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Neutral => "neutral",
            Self::Failure => "failure",
        }
    }
}

/// One annotation (F3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    /// The path of the finding, relative to the root, as it is.
    pub path: String,
    /// The line of the finding, or 1.
    pub start_line: u32,
    /// The same as `start_line`.
    pub end_line: u32,
    /// `failure`, `warning` or `notice`.
    pub annotation_level: &'static str,
    /// The code and the rule.
    pub title: String,
    /// The message and the fix, as `to_github` writes them.
    pub message: String,
    /// The finding's `detail`, when it has one.
    pub raw_details: Option<String>,
}

impl Annotation {
    fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("path".to_owned(), json!(self.path));
        out.insert("start_line".to_owned(), json!(self.start_line));
        out.insert("end_line".to_owned(), json!(self.end_line));
        out.insert("annotation_level".to_owned(), json!(self.annotation_level));
        out.insert("title".to_owned(), json!(self.title));
        out.insert("message".to_owned(), json!(self.message));
        if let Some(details) = &self.raw_details {
            out.insert("raw_details".to_owned(), json!(details));
        }
        Value::Object(out)
    }
}

/// The annotations of one request, and the findings they come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub annotations: Vec<Annotation>,
    /// The index in the findings of each annotation, in order.
    pub findings: Vec<usize>,
}

/// A check run, ready to be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRun {
    /// `output.title`: the verdict and the counts, as the last line of the text form.
    pub title: String,
    /// `output.summary`: the title, how many findings are annotations, and the findings with
    /// no path.
    pub summary: String,
    pub conclusion: Conclusion,
    pub batches: Vec<Batch>,
}

fn body(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

impl CheckRun {
    fn output(&self, annotations: Option<&Batch>) -> Value {
        let mut output = Map::new();
        output.insert("title".to_owned(), json!(self.title));
        output.insert("summary".to_owned(), json!(self.summary));
        if let Some(batch) = annotations {
            output.insert(
                "annotations".to_owned(),
                Value::Array(batch.annotations.iter().map(Annotation::to_value).collect()),
            );
        }
        Value::Object(output)
    }

    /// The body of `POST /repos/{owner}/{repo}/check-runs` for commit `head_sha`.
    #[must_use]
    pub fn create_body(&self, head_sha: &str) -> String {
        body(&json!({
            "name": CHECK_RUN_NAME,
            "head_sha": head_sha,
            "status": "in_progress",
            "output": self.output(None),
        }))
    }

    /// The bodies of the `PATCH /repos/{owner}/{repo}/check-runs/{id}` requests, in order: one
    /// per batch, at least one; the last completes the check run.
    #[must_use]
    pub fn update_bodies(&self) -> Vec<String> {
        if self.batches.is_empty() {
            return vec![self.complete_body()];
        }
        let last = self.batches.len() - 1;
        self.batches
            .iter()
            .enumerate()
            .map(|(position, batch)| {
                let mut value = Map::new();
                if position == last {
                    value.insert("status".to_owned(), json!("completed"));
                    value.insert("conclusion".to_owned(), json!(self.conclusion.as_str()));
                }
                value.insert("output".to_owned(), self.output(Some(batch)));
                body(&Value::Object(value))
            })
            .collect()
    }

    /// The body that completes the check run with no annotation: after a batch failed.
    #[must_use]
    pub fn complete_body(&self) -> String {
        body(&json!({
            "status": "completed",
            "conclusion": self.conclusion.as_str(),
            "output": self.output(None),
        }))
    }
}

/// `text` with at most `max` characters, the last one the marker when it was cut.
pub(crate) fn cut_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push(MARKER);
    out
}

/// `text` with at most `max` bytes, cut on a character boundary, the marker last when cut.
fn cut_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let room = max.saturating_sub(MARKER.len_utf8());
    let mut end = 0;
    for (at, c) in text.char_indices() {
        if at + c.len_utf8() > room {
            break;
        }
        end = at + c.len_utf8();
    }
    let mut out = text.get(..end).unwrap_or_default().to_owned();
    out.push(MARKER);
    out
}

fn annotation(finding: &Finding, path: &str) -> Annotation {
    let line = finding.line.unwrap_or(1).max(1);
    Annotation {
        path: path.to_owned(),
        start_line: line,
        end_line: line,
        annotation_level: match finding.severity {
            Severity::Error => "failure",
            Severity::Warning => "warning",
            Severity::Info => "notice",
        },
        title: cut_chars(
            &format!("{} {}", finding.code, finding.rule),
            ANNOTATION_TITLE_MAX_CHARS,
        ),
        message: cut_bytes(
            &format!("{}\nfix: {}", finding.message, finding.fix),
            ANNOTATION_MESSAGE_MAX_BYTES,
        ),
        raw_details: finding
            .detail
            .as_deref()
            .map(|detail| cut_bytes(detail, ANNOTATION_MESSAGE_MAX_BYTES)),
    }
}

/// The check run of `findings`, in report order.
#[must_use]
pub fn check_run(findings: &[Finding]) -> CheckRun {
    let counts = Summary::of(findings, 0, 0);
    let verdict = if counts.errors == 0 {
        "conform"
    } else {
        "not conform"
    };
    let title = format!(
        "{verdict}: {}, {}, {}",
        plural(counts.errors, "error"),
        plural(counts.warnings, "warning"),
        plural(counts.infos, "info"),
    );
    let conclusion = if counts.errors > 0 {
        Conclusion::Failure
    } else if counts.warnings > 0 || counts.infos > 0 {
        Conclusion::Neutral
    } else {
        Conclusion::Success
    };

    let mut annotated = Vec::new();
    let mut pathless = Vec::new();
    for (at, finding) in findings.iter().enumerate() {
        match &finding.path {
            Some(path) => annotated.push((at, annotation(finding, path))),
            None => pathless.push(finding),
        }
    }

    let mut summary = format!("{title}\n");
    match annotated.len() {
        0 => {}
        1 => summary.push_str("\n1 finding is annotated on its file.\n"),
        count => summary.push_str(&format!(
            "\n{count} findings are annotated on their files.\n"
        )),
    }
    if !pathless.is_empty() {
        summary.push_str("\nFindings with no file:\n\n");
        for finding in pathless {
            summary.push_str(&format!(
                "- {} {} {}: {} (fix: {})\n",
                label(finding.severity),
                finding.code,
                finding.rule,
                finding.message,
                finding.fix
            ));
        }
    }

    let batches = annotated
        .chunks(ANNOTATIONS_PER_REQUEST)
        .map(|chunk| Batch {
            annotations: chunk.iter().map(|(_, a)| a.clone()).collect(),
            findings: chunk.iter().map(|(at, _)| *at).collect(),
        })
        .collect();
    CheckRun {
        title,
        summary: cut_chars(&summary, OUTPUT_TEXT_MAX_CHARS),
        conclusion,
        batches,
    }
}
