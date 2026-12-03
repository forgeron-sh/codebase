//! The flaky tasks and flaky tests of a run as GitHub Actions workflow commands (MIS-0041):
//! one `::warning` per item, escaped as [`super::to_github`] escapes its findings. It takes
//! plain strings and numbers: this crate knows neither the scheduler nor JUnit.

use super::{escape_data, escape_property};

/// A step shows at most this many warnings as annotations (design/08 section 5.1).
pub const ANNOTATIONS_SHOWN: usize = 10;

/// One flaky item of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaky<'a> {
    /// A task that failed and then passed on attempt `attempt` of at most `of`.
    Task { id: &'a str, attempt: u32, of: u32 },
    /// A test of task `id` that failed and then passed, as the run's JSON names it.
    Test { test: &'a str, id: &'a str },
}

/// The workflow commands of `items`, one line each, in order; when there are more than
/// [`ANNOTATIONS_SHOWN`], every line is printed and one last `::notice` says how many there
/// are. Empty when nothing is flaky.
#[must_use]
pub fn flaky_to_github(items: &[Flaky<'_>]) -> String {
    let title = escape_property("flaky");
    let mut out = String::new();
    for item in items {
        let message = match item {
            Flaky::Task { id, attempt, of } => {
                format!("flaky: {id} passed on attempt {attempt} of {of}")
            }
            Flaky::Test { test, id } => format!("flaky: {test} in {id} failed then passed"),
        };
        out.push_str(&format!(
            "::warning title={title}::{}\n",
            escape_data(&message)
        ));
    }
    if items.len() > ANNOTATIONS_SHOWN {
        out.push_str(&format!(
            "::notice title={title}::{}\n",
            escape_data(&format!(
                "{} flaky tasks and tests: a step shows {ANNOTATIONS_SHOWN} warnings as annotations; the run JSON (--json) has them all",
                items.len()
            ))
        ));
    }
    out
}
