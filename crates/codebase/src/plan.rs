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

use codebase_contract::StepEntry;
use codebase_model::Workspace;
use codebase_model::contract::Contract;
use codebase_plan::{Base, Change, Plan, Repository, WhenValues, plan_affected_with, plan_with};
use codebase_tools::Platform;

use crate::affected::{Loaded, gather, load_base, sources};
use crate::check::{clock, load_everything};
use crate::workspace::load_model;

const EXIT_PLAN: u8 = 1;

/// The hook whose steps are being planned, when a git hook runs them (MIS-0094): its contract
/// is the one that was loaded once, with the workflow of its steps, and its staged files shape
/// the plan.
static HOOK: std::sync::Mutex<Option<std::sync::Arc<crate::hooks::Hook>>> =
    std::sync::Mutex::new(None);

pub(crate) fn set_hook(hook: Option<std::sync::Arc<crate::hooks::Hook>>) {
    if let Ok(mut slot) = HOOK.lock() {
        *slot = hook;
    }
}

fn current_hook() -> Option<std::sync::Arc<crate::hooks::Hook>> {
    HOOK.lock().ok().and_then(|slot| slot.clone())
}

/// How the plan is printed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

pub(crate) fn run(
    targets: &[&str],
    affected: Option<&str>,
    platform: Option<Platform>,
    format: Format,
) -> ExitCode {
    match build(targets, affected, platform) {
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
    platform: Option<Platform>,
) -> Result<(Plan, Contract), ExitCode> {
    build_with_workspace(targets, affected, platform).map(|(plan, contract, _)| (plan, contract))
}

/// [`build`], with the workspace model the plan was made from (`explain hash` reads its
/// projects and edges).
pub(crate) fn build_with_workspace(
    targets: &[&str],
    affected: Option<&str>,
    platform: Option<Platform>,
) -> Result<(Plan, Contract, Workspace), ExitCode> {
    let now = clock(None)?;
    let hook = current_hook();
    let (loaded_text, loaded) = load_everything(now)?;
    let crate::extends::Loaded {
        contract: loaded_contract,
        fragments: loaded_fragments,
        model,
        engine_sources,
        ..
    } = loaded;
    let (contract, text, fragments) = match &hook {
        // The hook loaded the contract once and hands it down (NB-0126 N1).
        Some(hook) => (
            hook.contract.clone(),
            hook.text.clone(),
            std::sync::Arc::clone(&hook.fragments),
        ),
        None => (
            loaded_contract,
            loaded_text,
            std::sync::Arc::new(loaded_fragments),
        ),
    };
    let values = when_values(&contract, platform, hook.as_deref())?;
    let (_, workspace) = load_model(&contract, &text)?;
    let fragments: &[crate::extends::Fragment] = &fragments;
    let head_sources = sources(fragments, &text);
    let root = std::path::Path::new(".");
    let engines = crate::engine_tasks::specs(
        &model,
        &engine_sources,
        &contract,
        &workspace,
        Some(now),
        root,
    );
    let repository = Repository {
        contract: &contract,
        sources: &head_sources,
        workspace: &workspace,
        engines: &engines,
    };
    let planned = match affected {
        None => plan_with(&repository, targets, &values),
        Some(rev) => {
            let change = gather(rev)?;
            let loaded = load_base(&change.merge_base, &text, fragments, now)?;
            let base_sources;
            let base_engines;
            let base = match &loaded {
                Loaded::Repository(at) => {
                    base_sources = sources(fragments, &at.text);
                    base_engines = crate::engine_tasks::specs(
                        &model,
                        &engine_sources,
                        &at.contract,
                        &at.workspace,
                        Some(now),
                        root,
                    );
                    Base::Repository(Repository {
                        contract: &at.contract,
                        sources: &base_sources,
                        workspace: &at.workspace,
                        engines: &base_engines,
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
            plan_affected_with(&repository, &base, &change, targets, &values)
        }
    };
    match planned {
        Ok(mut plan) => {
            if let Some(hook) = &hook {
                hook.apply(&mut plan)?;
            }
            Ok((plan, contract, workspace))
        }
        Err(errors) => {
            for error in &errors {
                crate::print::stderr(&error.render());
            }
            if errors.len() > 1 {
                crate::print::stderr(&format!("error: {} problems\n", errors.len()));
            }
            // A `when` that cannot be evaluated is a problem of the contract (exit 2), the
            // other plan errors are plan errors (exit 1).
            let code = if errors.iter().any(codebase_plan::Error::is_contract) {
                crate::workspace::EXIT_CONTRACT
            } else {
                EXIT_PLAN
            };
            Err(ExitCode::from(code))
        }
    }
}

/// True when a step of a workflow has a `matrix` or a `when`.
fn has_matrix_or_when(contract: &Contract) -> bool {
    contract.workflows.values().any(|workflow| {
        workflow.steps.iter().any(|step| match step {
            StepEntry::Table(table) => table.matrix.is_some() || table.when.is_some(),
            StepEntry::Text(_) => false,
        })
    })
}

/// The values every `when` of the plan reads (DEC-0058): `env` limited to the names `[env]`
/// declares, read by the function the environment of a task uses, `CI`, `HEAD`'s branch and
/// commit, and the platform, the same one `codebase run --platform` takes. Nothing is gathered
/// for a contract with no `matrix` and no `when`: such a plan needs no platform and no `git`.
pub(crate) fn when_values(
    contract: &Contract,
    platform: Option<Platform>,
    hook: Option<&crate::hooks::Hook>,
) -> Result<WhenValues, ExitCode> {
    if !has_matrix_or_when(contract) {
        return Ok(WhenValues::default());
    }
    let platform = crate::exec::platform_or_fail(platform)?;
    let system = crate::exec::System::host();
    let environment: crate::exec::Environment = std::env::vars_os().collect();
    let env = crate::exec::declared_values(&environment, &[contract.env.as_ref()], system)
        .into_iter()
        .map(|(name, value)| (name, value.to_string_lossy().into_owned()))
        .collect();
    let ci = crate::exec::lookup(&environment, "CI", system).is_some_and(|value| {
        let value = value.to_string_lossy();
        !(value.is_empty() || value == "false" || value == "0")
    });
    let here = std::path::Path::new(".");
    // Not a repository, or no `git`: the values are empty; a `when` that reads them then sees
    // an empty branch, as for a detached `HEAD`.
    let git_branch = codebase_vcs::head_branch(here).unwrap_or_default();
    let git_sha = codebase_vcs::head_sha(here).unwrap_or_default();
    Ok(WhenValues {
        env,
        ci,
        git_branch,
        git_sha,
        platform_id: platform.id().to_owned(),
        platform_os: platform.os().to_owned(),
        platform_arch: platform.arch().to_owned(),
        hook: hook
            .map(|hook| hook.event_name().to_owned())
            .unwrap_or_default(),
        staged: hook.map(|hook| hook.staged.clone()).unwrap_or_default(),
    })
}
