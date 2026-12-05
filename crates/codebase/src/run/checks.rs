//! `codebase run --checks github` (MIS-0052, `docs/ci.md`): one completed check run per step
//! instance, posted after the run with the token rules and the fallback of
//! `codebase check --annotate github`. It never changes the exit code of the run: what cannot be
//! posted is one `codebase:` line on standard error, and the report is printed as it always is.
//!
//! Nothing of any task's output is in a body: the bodies are made by `codebase_report::steps`
//! from the model of the run only.

use codebase_github::{Posting, Token, codes};
use codebase_report::steps::{Instance, check_runs};

use crate::annotate::{Missing, client, commit, missing};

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

/// Posts the check runs of `instances`, the instances of a finished run.
pub(super) fn post(instances: &[Instance]) -> Posted {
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
    let bodies = check_runs(instances, &commit);
    let mut sent = 0_usize;
    for body in &bodies {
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
