//! `codebase plan <target>... [--format text|json]`: the tasks the targets need, in the order
//! they can run, from the contract as `codebase check` reads it (its layers merged) and the
//! workspace model (design/06 sections 2 and 3). Nothing is run and nothing is written.
//!
//! Exit codes: 0 the plan was printed; 1 a plan error (a cycle, a task or a project that does
//! not exist, a target that selects nothing) or a manifest that cannot be read; 2 the contract
//! is invalid; 4 the environment (no `git`, not a repository, no clock).

use std::process::ExitCode;

use codebase_model::CONTRACT_FILE;
use codebase_model::contract::Contract;
use codebase_plan::{Plan, Repository, Source, plan};

use crate::check::{clock, load_contract_with_fragments};
use crate::workspace::load_model;

const EXIT_PLAN: u8 = 1;

/// How the plan is printed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

pub(crate) fn run(targets: &[&str], format: Format) -> ExitCode {
    match build(targets) {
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

/// The plan of `targets` and the merged contract it was made from; an error is printed, with
/// the exit code of `codebase plan`.
pub(crate) fn build(targets: &[&str]) -> Result<(Plan, Contract), ExitCode> {
    let now = clock(None)?;
    let (contract, text, fragments) = load_contract_with_fragments(now)?;
    let (_, workspace) = load_model(&contract, &text)?;
    let mut sources: Vec<Source<'_>> = fragments
        .iter()
        .map(|fragment| Source {
            layer: Some(fragment.layer.as_str()),
            file: fragment.path.as_str(),
            text: fragment.text.as_str(),
        })
        .collect();
    sources.push(Source {
        layer: None,
        file: CONTRACT_FILE,
        text: &text,
    });
    let repository = Repository {
        contract: &contract,
        sources: &sources,
        workspace: &workspace,
    };
    match plan(&repository, targets) {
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
