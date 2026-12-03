//! JUnit XML reports read into test outcomes (MIS-0041): bytes in, outcomes out. This crate
//! reads no file, no clock and no environment, and starts no process.
//!
//! The parser is `roxmltree` (spike S6, `research/junit-xml.md`), which refuses any document
//! with a DTD: no entity, internal or external, is ever expanded or resolved, and the
//! "billion laughs" is refused before anything is expanded. A report is read as the three
//! runners of S6 write it (vitest, cargo-nextest, bun test):
//!
//! - the root is `<testsuites>` or a lone `<testsuite>`; `<testsuite>` may nest (bun);
//! - a test is identified by the `name` of every enclosing `<testsuite>` (outermost first),
//!   the `classname` and the `name` of its `<testcase>`; two cases with the same identity in
//!   one attempt are kept apart by their occurrence (0, 1, ...);
//! - a `<failure>` or an `<error>` makes it `failed` (nextest's `<rerunFailure>` beside it
//!   too); else a `<skipped>` makes it `skipped`; else a `<flakyFailure>` or `<flakyError>`
//!   (nextest: it failed, then passed on a rerun) makes it `flaky`; else it `passed`;
//! - the `message` of its first failure-like element is kept, cut to [`MESSAGE_LIMIT`] bytes on
//!   a character boundary; the bodies of `<failure>`, `<system-out>` and `<system-err>` are
//!   not kept (their size, and the secrets a test may print);
//! - anything else (`time`, `<properties>`, unknown elements and attributes) is ignored.

use std::collections::HashMap;

/// The bytes of a failure's `message` that are kept.
pub const MESSAGE_LIMIT: usize = 1024;

/// The nodes (elements, texts, attributes...) a report may have: a second bound beside the
/// size of the file, which the caller limits.
pub const NODES_LIMIT: u32 = 1_000_000;

/// The outcome of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    /// A `<failure>` or an `<error>`.
    Failed,
    Skipped,
    /// It failed and then passed: inside one report, or across the attempts of a task.
    Flaky,
}

/// One `<testcase>` of a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The `name` of every enclosing `<testsuite>`, outermost first.
    pub suites: Vec<String>,
    pub classname: String,
    pub name: String,
    /// 0, or the rank of this case among the earlier cases with the same identity.
    pub occurrence: u32,
    pub outcome: Outcome,
    /// The `message` of its first failure-like element, cut to [`MESSAGE_LIMIT`] bytes.
    pub message: Option<String>,
}

/// A report that cannot be read, in one line.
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

fn error(what: impl Into<String>) -> ParseError {
    ParseError { what: what.into() }
}

/// One test across the attempts of a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    pub suites: Vec<String>,
    pub classname: String,
    pub name: String,
    pub occurrence: u32,
    /// The outcome of the last attempt whose reports hold it; `flaky` when an earlier result
    /// of it failed (or was flaky) and the last one passed.
    pub outcome: Outcome,
    /// Its outcome in each attempt whose reports hold it, in order.
    pub attempts: Vec<(u32, Outcome)>,
    /// The message of its last failure, if any.
    pub message: Option<String>,
}

/// `text` cut to at most `limit` bytes, on a character boundary.
fn cut(text: &str, limit: usize) -> String {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    text.get(..end).unwrap_or_default().to_owned()
}

/// The cases of a report, in document order.
///
/// # Errors
///
/// The report is not UTF-8, not well-formed XML, holds a DTD, has more than [`NODES_LIMIT`]
/// nodes, or its root is neither `<testsuites>` nor `<testsuite>`.
pub fn parse(bytes: &[u8]) -> Result<Vec<Case>, ParseError> {
    let text =
        std::str::from_utf8(bytes).map_err(|e| error(format!("the report is not UTF-8 ({e})")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: NODES_LIMIT,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options).map_err(|e| {
        let what = if matches!(e, roxmltree::Error::DtdDetected) {
            "the report holds a DTD, which is never read (no entity is resolved)".to_owned()
        } else if matches!(e, roxmltree::Error::NodesLimitReached) {
            format!("the report has more than {NODES_LIMIT} XML nodes")
        } else {
            format!("the report is not well-formed XML: {e}")
        };
        error(what)
    })?;
    let root = document.root_element();
    let name = root.tag_name().name();
    if name != "testsuites" && name != "testsuite" {
        return Err(error(format!(
            "the root element is `<{}>`, not `<testsuites>` or `<testsuite>`",
            name.escape_debug()
        )));
    }
    let mut cases = Vec::new();
    let mut suites = Vec::new();
    walk(root, &mut suites, &mut cases);
    renumber(&mut cases);
    Ok(cases)
}

/// The cases under `node`, which is a `<testsuites>`, a `<testsuite>` or a `<testcase>`.
fn walk(node: roxmltree::Node<'_, '_>, suites: &mut Vec<String>, cases: &mut Vec<Case>) {
    match node.tag_name().name() {
        "testsuites" => {
            for child in node.children().filter(roxmltree::Node::is_element) {
                walk(child, suites, cases);
            }
        }
        "testsuite" => {
            suites.push(node.attribute("name").unwrap_or_default().to_owned());
            for child in node.children().filter(roxmltree::Node::is_element) {
                walk(child, suites, cases);
            }
            suites.pop();
        }
        "testcase" => cases.push(case(node, suites)),
        _ => {}
    }
}

fn case(node: roxmltree::Node<'_, '_>, suites: &[String]) -> Case {
    let mut failed = false;
    let mut skipped = false;
    let mut flaky = false;
    let mut message: Option<String> = None;
    for child in node.children().filter(roxmltree::Node::is_element) {
        let failure_like = match child.tag_name().name() {
            "failure" | "error" => {
                failed = true;
                true
            }
            "rerunFailure" | "rerunError" => true,
            "flakyFailure" | "flakyError" => {
                flaky = true;
                true
            }
            "skipped" => {
                skipped = true;
                false
            }
            _ => false,
        };
        if failure_like && message.is_none() {
            message = child
                .attribute("message")
                .map(|text| cut(text, MESSAGE_LIMIT));
        }
    }
    let outcome = if failed {
        Outcome::Failed
    } else if skipped {
        Outcome::Skipped
    } else if flaky {
        Outcome::Flaky
    } else {
        Outcome::Passed
    };
    if matches!(outcome, Outcome::Passed | Outcome::Skipped) {
        message = None;
    }
    Case {
        suites: suites.to_vec(),
        classname: node.attribute("classname").unwrap_or_default().to_owned(),
        name: node.attribute("name").unwrap_or_default().to_owned(),
        occurrence: 0,
        outcome,
        message,
    }
}

type Identity = (Vec<String>, String, String, u32);

fn identity(case: &Case) -> Identity {
    (
        case.suites.clone(),
        case.classname.clone(),
        case.name.clone(),
        case.occurrence,
    )
}

/// Numbers the cases that share an identity, in order: the cases of one report, or of all the
/// reports of one attempt put together.
pub fn renumber(cases: &mut [Case]) {
    let mut seen: HashMap<(Vec<String>, String, String), u32> = HashMap::new();
    for case in cases.iter_mut() {
        let count = seen
            .entry((
                case.suites.clone(),
                case.classname.clone(),
                case.name.clone(),
            ))
            .or_insert(0);
        case.occurrence = *count;
        *count = count.saturating_add(1);
    }
}

/// The tests of the attempts of a task, each attempt's cases numbered ([`renumber`]): every
/// test in the order it was first seen, with its outcome in each attempt and its final one.
#[must_use]
pub fn merge(attempts: &[(u32, Vec<Case>)]) -> Vec<Test> {
    let mut tests: Vec<Test> = Vec::new();
    let mut index: HashMap<Identity, usize> = HashMap::new();
    for (attempt, cases) in attempts {
        for case in cases {
            let key = identity(case);
            let position = match index.get(&key) {
                Some(position) => *position,
                None => {
                    index.insert(key, tests.len());
                    tests.push(Test {
                        suites: case.suites.clone(),
                        classname: case.classname.clone(),
                        name: case.name.clone(),
                        occurrence: case.occurrence,
                        outcome: case.outcome,
                        attempts: Vec::new(),
                        message: None,
                    });
                    tests.len().saturating_sub(1)
                }
            };
            if let Some(test) = tests.get_mut(position) {
                test.attempts.push((*attempt, case.outcome));
                if case.message.is_some() {
                    test.message.clone_from(&case.message);
                }
            }
        }
    }
    for test in &mut tests {
        let (earlier, last) = match test.attempts.split_last() {
            Some((last, earlier)) => (earlier, last.1),
            None => continue,
        };
        let failed_before = earlier
            .iter()
            .any(|(_, outcome)| matches!(outcome, Outcome::Failed | Outcome::Flaky));
        test.outcome = if last == Outcome::Passed && failed_before {
            Outcome::Flaky
        } else {
            last
        };
    }
    tests
}
