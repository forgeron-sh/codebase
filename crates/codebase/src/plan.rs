//! `codebase plan <target>... [--format text|json]`: the tasks the targets need, in the order
//! they can run, from the contract as `codebase check` reads it (its layers merged) and the
//! workspace model (design/06 sections 2 and 3). Nothing is run and nothing is written.
//!
//! Exit codes: 0 the plan was printed; 1 a plan error (a cycle, a task or a project that does
//! not exist, a target that selects nothing) or a manifest that cannot be read; 2 the contract
//! is invalid; 4 the environment (no `git`, not a repository, no clock).

use std::process::ExitCode;

use codebase_model::CONTRACT_FILE;
use codebase_plan::{Repository, Source, plan};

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
    let now = match clock(None) {
        Ok(now) => now,
        Err(code) => return code,
    };
    let (contract, text, fragments) = match load_contract_with_fragments(now) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let (_, workspace) = match load_model(&contract, &text) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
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
        Ok(plan) => {
            match format {
                Format::Text => print!("{}", plan.to_text()),
                Format::Json => print!("{}", plan.to_json()),
            }
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in &errors {
                eprint!("{}", error.render());
            }
            if errors.len() > 1 {
                eprintln!("error: {} problems", errors.len());
            }
            ExitCode::from(EXIT_PLAN)
        }
    }
}
