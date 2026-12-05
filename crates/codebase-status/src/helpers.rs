//! The pure helpers that fill the report from what the command reads.

use crate::{FindingCount, Projects, Severity, WaiverEntry};

/// A finding as `codebase check` reports it: only its rule, severity and project are kept.
#[derive(Clone, Debug)]
pub struct FindingInput {
    pub rule: String,
    pub severity: Severity,
    pub project: Option<String>,
    pub path: Option<String>,
    pub message: String,
}

/// A waiver of the contract: its reason is read and dropped.
#[derive(Clone, Debug)]
pub struct WaiverInput {
    pub rule: String,
    pub project: Option<String>,
    pub reason: Option<String>,
    pub expires: String,
    pub owner: String,
}

/// A project of the workspace model.
#[derive(Clone, Debug)]
pub struct ProjectInput {
    pub kind: Option<String>,
    pub languages: Vec<String>,
}

/// A remote URL read: the host and the two last segments of its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub host: String,
    pub owner: String,
    pub name: String,
}

#[must_use]
pub fn tally(_findings: &[FindingInput]) -> Vec<FindingCount> {
    Vec::new()
}

#[must_use]
pub fn waivers(_inputs: &[WaiverInput], _today: &str) -> Vec<WaiverEntry> {
    Vec::new()
}

#[must_use]
pub fn projects(_inputs: &[ProjectInput]) -> Projects {
    Projects::default()
}

#[must_use]
pub fn rfc3339_utc(_seconds: i64) -> Option<String> {
    None
}

#[must_use]
pub fn parse_remote(_url: &str) -> Option<Remote> {
    None
}

#[must_use]
pub fn ci_run_url(_server: &str, _repository: &str, _run_id: &str) -> String {
    String::new()
}
