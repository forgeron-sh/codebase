//! A finding: one thing a rule found wrong (or worth knowing) in the repository. The type is
//! shared by the rules, which produce findings, and the report, which prints them.

use codebase_contract::Severity;
use schemars::JsonSchema;
use serde::Serialize;

/// Where the documentation of a rule lives. A placeholder host until the product has a
/// domain (design/10 section 4 writes `https://<domain>/r/<rule>`).
pub const DOCS_RULES: &str = "https://docs.codebase.invalid/r/";

/// A finding, with what DEC-0039 asks of an error: a code, what, why, how to fix, a docs link
/// and a place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Finding {
    /// The id of the rule.
    pub rule: String,
    /// `CBK-03nn`: the family of the finding.
    pub code: String,
    pub severity: Severity,
    /// The project the finding is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The file the finding points at, relative to the root, with `/` separators.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The 1-based line in `path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// What is wrong, one line, the subject first.
    pub message: String,
    /// The rule or invariant, one line.
    pub why: String,
    /// What to do: a command or a precise edit.
    pub fix: String,
    /// The documentation of the rule.
    pub docs: String,
    /// What a delegated tool said that has no field of its own, kept as the tool printed it
    /// (lines separated by `\n`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Finding {
    /// A finding of `rule` with no place yet; the docs link is the rule's page.
    #[must_use]
    pub fn new(
        rule: &str,
        code: &str,
        severity: Severity,
        message: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            rule: rule.to_owned(),
            code: code.to_owned(),
            severity,
            project: None,
            path: None,
            line: None,
            message: message.into(),
            why: why.into(),
            fix: fix.into(),
            docs: format!("{DOCS_RULES}{rule}"),
            detail: None,
        }
    }

    /// The project the finding is about.
    #[must_use]
    pub fn in_project(mut self, project: &str) -> Self {
        self.project = Some(project.to_owned());
        self
    }

    /// The file, and the line when there is one.
    #[must_use]
    pub fn at(mut self, path: &str, line: Option<u32>) -> Self {
        self.path = Some(path.to_owned());
        self.line = line;
        self
    }

    /// What the tool said that does not fit the other fields.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The total order of the output: by project (none first), file, line, rule, message.
    /// The same on every operating system.
    #[must_use]
    pub fn order(&self) -> impl Ord + '_ {
        (
            self.project.as_deref(),
            self.path.as_deref(),
            self.line,
            self.rule.as_str(),
            self.message.as_str(),
        )
    }
}
