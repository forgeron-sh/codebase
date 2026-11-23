//! The self-test of a rule (design/03 section 9): the parts that are pure. A rule directory
//! holds `rule.toml` (the rule, as a fragment of a contract), `pass/` and `fail/` (two
//! repositories) and `expect.toml`, the findings the `fail` repository must give, exactly.
//! The command reads the directories and builds the model; this module reads `expect.toml`
//! and compares.
//!
//! ```toml
//! [[finding]]
//! project = "apps/web"          # each key is optional; a key that is given must be equal
//! path = "apps/web/README.md"
//! line = 3
//! ```

use codebase_model::Finding;
use serde_json::Value;

/// One finding the `fail` fixture must give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub project: Option<String>,
    pub path: Option<String>,
    pub line: Option<u32>,
}

impl Expected {
    fn matches(&self, finding: &Finding) -> bool {
        self.project
            .as_ref()
            .is_none_or(|p| finding.project.as_ref() == Some(p))
            && self
                .path
                .as_ref()
                .is_none_or(|p| finding.path.as_ref() == Some(p))
            && self.line.is_none_or(|l| finding.line == Some(l))
    }

    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(project) = &self.project {
            parts.push(format!("project `{project}`"));
        }
        if let Some(path) = &self.path {
            parts.push(format!("path `{path}`"));
        }
        if let Some(line) = self.line {
            parts.push(format!("line {line}"));
        }
        if parts.is_empty() {
            "a finding".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

/// Reads `expect.toml`.
///
/// # Errors
///
/// The text is not TOML, has no `[[finding]]`, or a key is of the wrong type.
pub fn parse_expect(text: &str) -> Result<Vec<Expected>, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let value = serde_json::to_value(&table).map_err(|e| e.to_string())?;
    let findings = value
        .get("finding")
        .and_then(Value::as_array)
        .ok_or_else(|| "expect.toml has no `[[finding]]`".to_owned())?;
    let mut expected = Vec::new();
    for entry in findings {
        let text = |key: &str| -> Result<Option<String>, String> {
            match entry.get(key) {
                None => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.clone())),
                Some(_) => Err(format!("`{key}` of a `[[finding]]` must be a string")),
            }
        };
        let line = match entry.get("line") {
            None => None,
            Some(value) => Some(
                value
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| "`line` of a `[[finding]]` must be a number".to_owned())?,
            ),
        };
        expected.push(Expected {
            project: text("project")?,
            path: text("path")?,
            line,
        });
    }
    if expected.is_empty() {
        return Err("expect.toml has no `[[finding]]`".to_owned());
    }
    Ok(expected)
}

/// Whether `findings` are exactly `expected`: no more and no fewer.
///
/// # Errors
///
/// What differs, one line per difference.
pub fn compare(expected: &[Expected], findings: &[&Finding]) -> Result<(), Vec<String>> {
    let mut left: Vec<&Finding> = findings.to_vec();
    let mut problems = Vec::new();
    for want in expected {
        match left.iter().position(|f| want.matches(f)) {
            Some(index) => {
                left.remove(index);
            }
            None => problems.push(format!(
                "expected {}, which no finding has",
                want.describe()
            )),
        }
    }
    for extra in left {
        problems.push(format!(
            "unexpected finding: {} ({}{}{})",
            extra.message,
            extra
                .project
                .as_deref()
                .map_or_else(String::new, |p| format!("project `{p}`, ")),
            extra
                .path
                .as_deref()
                .map_or_else(|| "no path".to_owned(), |p| format!("path `{p}`")),
            extra
                .line
                .map_or_else(String::new, |l| format!(", line {l}")),
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}
