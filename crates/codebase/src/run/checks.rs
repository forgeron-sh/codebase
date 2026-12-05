//! `codebase run --checks github` (MIS-0052, `docs/ci.md`): one completed check run per step
//! instance, posted after the run with the token rules and the fallback of
//! `codebase check --annotate github`. It never changes the exit code of the run: what cannot be
//! posted is one `codebase:` line on standard error, and the report is printed as it always is.
//!
//! Nothing of any task's output is in a body: the bodies are made by `codebase_report::steps`
//! from the model of the run only.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use codebase_github::{Limits, Posting, Token, codes};
use codebase_report::steps::{Instance, check_runs};

use crate::annotate::{Missing, client, commit, missing};

/// How long the whole posting may take (MIS-0060, `docs/ci.md`): past it, the check runs not
/// posted yet are not.
const CHECKS_DEADLINE: Duration = Duration::from_secs(60);

/// The deadline of the posting; a debug build reads `CODEBASE_TEST_CHECKS_DEADLINE_MS`, so that
/// a short one can be tested.
fn checks_deadline() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(millis) = std::env::var("CODEBASE_TEST_CHECKS_DEADLINE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    {
        return Duration::from_millis(millis);
    }
    CHECKS_DEADLINE
}

/// What became of the posting: for each instance whether a check run that reports it was
/// posted, and the lines to say on standard error.
pub(super) struct Posted {
    pub(super) instances: Vec<bool>,
    pub(super) lines: Vec<String>,
}

fn warning(code: &str, reason: &str, posted: usize, total: usize) -> String {
    format!(
        "codebase: warning[{code}]: the check runs were not posted to the GitHub Checks API: {reason}; {posted} of {total} check runs posted, and the report above is complete; see docs/ci.md\n"
    )
}

fn inputs() -> Result<(codebase_github::Client, String, String), Missing> {
    let token = Token::from_env().ok_or_else(|| missing("`GITHUB_TOKEN` is not set"))?;
    let repository = std::env::var("GITHUB_REPOSITORY")
        .ok()
        .filter(|repository| codebase_github::valid_repository(repository))
        .ok_or_else(|| missing("`GITHUB_REPOSITORY` is not set to `owner/name`"))?;
    let commit = commit()?;
    Ok((client(token)?, repository, commit))
}

/// Posts the check runs of `instances`, the instances of a finished run. The run's
/// `interrupted` flag is looked at between two requests and while a retry waits, and the whole
/// posting has a deadline: past either, the rest is not posted and one warning says how many
/// were (MIS-0060).
pub(super) fn post(instances: &[Instance], interrupted: &Arc<AtomicBool>) -> Posted {
    let deadline = checks_deadline();
    let started = Instant::now();
    let limits = Limits {
        until: Some(started.checked_add(deadline).unwrap_or(started)),
        stop: Some(Arc::clone(interrupted)),
    };
    let stopped = || {
        if interrupted.load(Ordering::Relaxed) {
            Some("the run was interrupted while they were posted".to_owned())
        } else if limits.stopped().is_some() {
            Some(format!(
                "the posting passed its deadline of {} s",
                deadline.as_secs_f64()
            ))
        } else {
            None
        }
    };
    let mut posted = vec![false; instances.len()];
    let total = check_runs(instances, "").len();
    let (client, repository, commit) = match inputs() {
        Ok(inputs) => inputs,
        Err(error) => {
            // Whatever input failed, its code is that of the check runs.
            return Posted {
                instances: posted,
                lines: vec![warning(
                    codes::CHECKS_MISSING_INPUT,
                    &error.reason,
                    0,
                    total,
                )],
            };
        }
    };
    let client = client.with_limits(limits.clone());
    let bodies = check_runs(instances, &commit);
    let mut sent = 0_usize;
    let partial = |sent: usize, reason: &str, posted: Vec<bool>| Posted {
        instances: posted,
        lines: vec![warning(codes::CHECKS_PARTIAL, reason, sent, bodies.len())],
    };
    for body in &bodies {
        if let Some(reason) = stopped() {
            return partial(sent, &reason, posted);
        }
        match client.post_completed_check_run(&repository, &body.body) {
            Posting::Posted { .. } => {
                sent += 1;
                for position in &body.instances {
                    if let Some(flag) = posted.get_mut(*position) {
                        *flag = true;
                    }
                }
            }
            Posting::Fallback(fallback) => {
                if let Some(reason) = stopped() {
                    return partial(sent, &reason, posted);
                }
                let code = if sent > 0 {
                    codes::CHECKS_PARTIAL
                } else {
                    fallback.code
                };
                return Posted {
                    instances: posted,
                    lines: vec![warning(code, &fallback.reason, sent, bodies.len())],
                };
            }
        }
    }
    let noun = if sent == 1 { "check run" } else { "check runs" };
    Posted {
        instances: posted,
        lines: vec![format!(
            "codebase: {sent} {noun} posted to commit {commit} of {repository}\n"
        )],
    }
}

/// The line said when `--checks github` is given and no target of the run is a workflow (a
/// workflow of strings is posted too since MIS-0060).
pub(super) fn nothing() -> String {
    "codebase: --checks github posts nothing: no target of the run is a workflow; see docs/ci.md\n"
        .to_owned()
}
