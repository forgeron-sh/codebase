//! `codebase check --annotate github` (MIS-0040, `docs/ci.md`): the findings as annotations of a
//! check run of the GitHub Checks API, or, when the API cannot be used, as workflow commands on
//! standard output (F4 of `research/github-reporting-limits.md`: the runner reads them there).
//!
//! It never changes the exit code of `codebase check`: a failure to post is a fallback, said in
//! one `codebase:` line on standard error.

use std::fs;

use codebase_github::{Bodies, Client, DEFAULT_API_URL, Posting, ThreadSleeper, Token, codes};
use codebase_model::Finding;
use codebase_report::{check_run, to_github};

/// Why the fallback is taken before any request.
pub(crate) struct Missing {
    pub(crate) code: &'static str,
    pub(crate) reason: String,
}

pub(crate) fn missing(reason: impl Into<String>) -> Missing {
    Missing {
        code: codes::MISSING_INPUT,
        reason: reason.into(),
    }
}

/// Whether `text` is a commit id: 40 or 64 lowercase hex digits.
fn is_commit(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The commit the check run names (F10): the head of the pull request for a `pull_request` or
/// `pull_request_target` event (`pull_request.head.sha` of `GITHUB_EVENT_PATH`), else
/// `GITHUB_SHA`.
pub(crate) fn commit() -> Result<String, Missing> {
    let event = std::env::var("GITHUB_EVENT_NAME").unwrap_or_default();
    if matches!(event.as_str(), "pull_request" | "pull_request_target") {
        let path = std::env::var("GITHUB_EVENT_PATH")
            .ok()
            .filter(|path| !path.is_empty())
            .ok_or_else(|| missing(format!("`GITHUB_EVENT_PATH` is not set for a `{event}` event, so the head commit of the pull request is not known")))?;
        let head = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|value| {
                value
                    .pointer("/pull_request/head/sha")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .filter(|sha| is_commit(sha));
        return head.ok_or_else(|| {
            missing(format!(
                "the event file `{path}` has no `pull_request.head.sha` commit, so the head commit of the pull request is not known"
            ))
        });
    }
    std::env::var("GITHUB_SHA")
        .ok()
        .filter(|sha| is_commit(sha))
        .ok_or_else(|| missing("`GITHUB_SHA` is not set to a commit"))
}

/// The client of the environment: `GITHUB_API_URL` or the default base URL, and, in a debug
/// build with `CODEBASE_TEST_LOOPBACK=<port>`, the loopback route of the tests.
pub(crate) fn client(token: Token) -> Result<Client, Missing> {
    let base = std::env::var("GITHUB_API_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| DEFAULT_API_URL.to_owned());
    let sleeper = Box::new(ThreadSleeper);
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("CODEBASE_TEST_LOOPBACK")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
    {
        return Client::loopback_for_tests(&base, token, sleeper, port).map_err(|error| Missing {
            code: error.code,
            reason: error.message,
        });
    }
    Client::new(&base, token, sleeper).map_err(|error| Missing {
        code: error.code,
        reason: error.message,
    })
}

/// The one line of standard error that says why the fallback was taken.
fn fallback_line(code: &str, reason: &str, partial: bool) -> String {
    let printed = if partial {
        "the findings not yet sent are printed as workflow commands instead"
    } else {
        "the findings are printed as workflow commands instead"
    };
    format!(
        "codebase: warning[{code}]: the annotations were not posted to the GitHub Checks API: {reason}; {printed}, and a step shows only the first 10 errors and 10 warnings of them; see docs/ci.md"
    )
}

/// Posts `findings`, or prints them as workflow commands when that cannot be done.
pub(crate) fn github(findings: &[Finding]) {
    let run = check_run(findings);
    let inputs = (|| {
        let token = Token::from_env().ok_or_else(|| missing("`GITHUB_TOKEN` is not set"))?;
        let repository = std::env::var("GITHUB_REPOSITORY")
            .ok()
            .filter(|repository| codebase_github::valid_repository(repository))
            .ok_or_else(|| missing("`GITHUB_REPOSITORY` is not set to `owner/name`"))?;
        let commit = commit()?;
        Ok::<_, Missing>((client(token)?, repository, commit))
    })();
    let (client, repository, commit) = match inputs {
        Ok(inputs) => inputs,
        Err(missing) => {
            eprintln!("{}", fallback_line(missing.code, &missing.reason, false));
            print!("{}", to_github(findings));
            return;
        }
    };
    let updates = run.update_bodies();
    let complete = run.complete_body();
    let bodies = Bodies {
        create: &run.create_body(&commit),
        updates: &updates,
        complete: &complete,
    };
    match client.post_check_run(&repository, &bodies) {
        Posting::Posted { id } => {
            let annotations: usize = run.batches.iter().map(|b| b.annotations.len()).sum();
            eprintln!(
                "codebase: {annotations} annotation(s) posted to the check run `codebase check` (id {id}) of commit {commit} in {repository}"
            );
        }
        Posting::Fallback(fallback) => {
            let partial = fallback.created;
            eprintln!(
                "{}",
                fallback_line(fallback.code, &fallback.reason, partial)
            );
            if partial {
                // The findings with no path are in the summary of the check run already.
                let unsent: Vec<Finding> = run
                    .batches
                    .iter()
                    .skip(fallback.sent_updates)
                    .flat_map(|batch| &batch.findings)
                    .filter_map(|&at| findings.get(at).cloned())
                    .collect();
                print!("{}", to_github(&unsent));
            } else {
                print!("{}", to_github(findings));
            }
        }
    }
}
