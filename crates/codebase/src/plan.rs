//! `codebase plan <target>... [--affected --base <rev>] [--format text|json]`: the tasks the
//! targets need, in the order they can run, from the contract as `codebase check` reads it (its
//! layers merged) and the workspace model (design/06 sections 2 and 3). With `--affected`, only
//! the tasks the change from the merge base of `<rev>` and `HEAD` to the working tree can
//! reach, and the tasks they need (MIS-0039). Nothing is run and nothing is written.
//!
//! Exit codes: 0 the plan was printed; 1 a plan error (a cycle, a task or a project that does
//! not exist, a target that selects nothing) or a manifest that cannot be read; 2 the contract
//! is invalid, or `--base` names no commit (CBK-0702); 4 the environment (no `git`, not a
//! repository, no clock, a shallow clone without the base: CBK-0701, unrelated histories:
//! CBK-0703, a change that cannot be read: CBK-0704).

use std::process::ExitCode;

use codebase_model::contract::Contract;
use codebase_plan::{Base, Change, Plan, Repository, plan, plan_affected};

use crate::affected::{Loaded, gather, load_base, sources};
use crate::check::{clock, load_contract_with_fragments};
use crate::workspace::load_model;

const EXIT_PLAN: u8 = 1;

/// How the plan is printed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

pub(crate) fn run(targets: &[&str], affected: Option<&str>, format: Format) -> ExitCode {
    match build(targets, affected) {
        Ok((plan, _)) => {
            match format {
                Format::Text => crate::print::stdout(&plan.to_text()),
                Format::Json => crate::print::stdout(&plan.to_json()),
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

/// The plan of `targets`, of the tasks the change since the revision `affected` reaches when
/// it is given, and the merged contract it was made from; an error is printed, with the exit
/// code of `codebase plan`.
pub(crate) fn build(
    targets: &[&str],
    affected: Option<&str>,
) -> Result<(Plan, Contract), ExitCode> {
    let now = clock(None)?;
    let (contract, text, fragments) = load_contract_with_fragments(now)?;
    let (_, workspace) = load_model(&contract, &text)?;
    let head_sources = sources(&fragments, &text);
    let repository = Repository {
        contract: &contract,
        sources: &head_sources,
        workspace: &workspace,
    };
    let planned = match affected {
        None => plan(&repository, targets),
        Some(rev) => {
            let change = gather(rev)?;
            let loaded = load_base(&change.merge_base, &text, &fragments, now)?;
            let base_sources;
            let base = match &loaded {
                Loaded::Repository(at) => {
                    base_sources = sources(&fragments, &at.text);
                    Base::Repository(Repository {
                        contract: &at.contract,
                        sources: &base_sources,
                        workspace: &at.workspace,
                    })
                }
                Loaded::Everything(why) => Base::Everything(why),
            };
            let change = Change {
                base: rev,
                merge_base: &change.merge_base,
                head: &change.head,
                changed: &change.changed,
            };
            plan_affected(&repository, &base, &change, targets)
        }
    };
    match planned {
        Ok(plan) => Ok((plan, contract)),
        Err(errors) => {
            for error in &errors {
                crate::print::stderr(&error.render());
            }
            if errors.len() > 1 {
                crate::print::stderr(&format!("error: {} problems\n", errors.len()));
            }
            Err(ExitCode::from(EXIT_PLAN))
        }
    }
}
