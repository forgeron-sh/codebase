//! The payloads of a check run (MIS-0040 stub).

use codebase_model::Finding;

/// The name of the check run.
pub const CHECK_RUN_NAME: &str = "codebase check";
/// Annotations per request (F1).
pub const ANNOTATIONS_PER_REQUEST: usize = 50;
/// Characters of an annotation's `title` (F3).
pub const ANNOTATION_TITLE_MAX_CHARS: usize = 255;
/// Bytes of an annotation's `message` and `raw_details` (F3).
pub const ANNOTATION_MESSAGE_MAX_BYTES: usize = 64_000;
/// Characters of `output.summary` and `output.text` (F3).
pub const OUTPUT_TEXT_MAX_CHARS: usize = 65_535;

/// The conclusion of a check run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conclusion {
    Success,
    Neutral,
    Failure,
}

impl Conclusion {
    /// Stub.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        ""
    }
}

/// One annotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub annotation_level: &'static str,
    pub title: String,
    pub message: String,
    pub raw_details: Option<String>,
}

/// One request's annotations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub annotations: Vec<Annotation>,
    pub findings: Vec<usize>,
}

/// A check run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRun {
    pub title: String,
    pub summary: String,
    pub conclusion: Conclusion,
    pub batches: Vec<Batch>,
}

impl CheckRun {
    /// Stub.
    #[must_use]
    pub fn create_body(&self, _head_sha: &str) -> String {
        String::new()
    }

    /// Stub.
    #[must_use]
    pub fn update_bodies(&self) -> Vec<String> {
        Vec::new()
    }

    /// Stub.
    #[must_use]
    pub fn complete_body(&self) -> String {
        String::new()
    }
}

/// Stub.
#[must_use]
pub fn check_run(_findings: &[Finding]) -> CheckRun {
    CheckRun {
        title: String::new(),
        summary: String::new(),
        conclusion: Conclusion::Success,
        batches: Vec::new(),
    }
}
