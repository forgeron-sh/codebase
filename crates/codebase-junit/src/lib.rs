//! JUnit XML reports read into test outcomes (MIS-0041): bytes in, outcomes out. This crate
//! reads no file, no clock and no environment, and starts no process.
//!
//! Stub: the checks of milestone J2 are written against this interface first.

/// The outcome of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
    Flaky,
}

/// One `<testcase>` of a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub suites: Vec<String>,
    pub classname: String,
    pub name: String,
    pub occurrence: u32,
    pub outcome: Outcome,
    pub message: Option<String>,
}

/// A report that cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub what: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.what)
    }
}

impl std::error::Error for ParseError {}

/// One test across the attempts of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    pub suites: Vec<String>,
    pub classname: String,
    pub name: String,
    pub occurrence: u32,
    pub outcome: Outcome,
    pub attempts: Vec<(u32, Outcome)>,
    pub message: Option<String>,
}

/// The cases of a report.
///
/// # Errors
///
/// Not implemented yet.
pub fn parse(_bytes: &[u8]) -> Result<Vec<Case>, ParseError> {
    Err(ParseError {
        what: "not implemented".to_owned(),
    })
}

/// Numbers the cases of one attempt that share an identity.
pub fn renumber(_cases: &mut [Case]) {}

/// The tests of the attempts of a task.
#[must_use]
pub fn merge(_attempts: &[(u32, Vec<Case>)]) -> Vec<Test> {
    Vec::new()
}
