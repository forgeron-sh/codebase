//! The problems of `matrix` and `when` that need the CEL engine or the selector reader of
//! `codebase-rules`, so the contract crate cannot find them (MIS-0051, DEC-0058 6 and 8): a
//! `when` that is not CEL, a `when` that reads a name of `env` that `[env]` does not declare,
//! and a `project` axis that is not a selector. Found by the same functions as the contract's
//! own, in the same shape ([`WorkflowProblem`]), so that `codebase check`, `codebase plan` and
//! every command that loads the contract report them alike.
//!
//! Each rule is classified for a text that has `extends` (MIS-0050): the syntax of a `when`
//! and of a selector depend on the step's own table, which a later text replaces whole, so
//! they are per-text rules; which names `[env]` declares depends on the merged contract (a
//! layer may declare them), so it is a whole-contract rule, found only where the contract is
//! merged.

use std::collections::BTreeSet;

use codebase_model::contract::{Contract, StepEntry, WorkflowProblem, codes};
use codebase_rules::Selector;
use codebase_rules::when::compile;

use crate::reference::is_plain_path;

/// The names `pass` and `hashed` of `[env]` declare.
fn declared(contract: &Contract) -> BTreeSet<&str> {
    contract
        .env
        .iter()
        .flat_map(|env| env.pass.iter().chain(&env.hashed))
        .map(String::as_str)
        .collect()
}

/// The problems of `when` and of the `project` axis of every table step of `contract`.
/// `whole` is true when `contract` is the merged contract, or a text with no `extends`: the
/// names of `env` are then checked against `[env]`; for a text with `extends` they are not,
/// since a layer may declare them.
#[must_use]
pub fn when_problems(contract: &Contract, whole: bool) -> Vec<WorkflowProblem> {
    let names = declared(contract);
    let mut out = Vec::new();
    for (name, workflow) in &contract.workflows {
        for (index, entry) in workflow.steps.iter().enumerate() {
            let StepEntry::Table(table) = entry else {
                continue;
            };
            let at = format!("workflow `{name}`, step {} (`{}`)", index + 1, table.id);
            let mut problem = |code: &'static str, key: &'static str, what: String, why, fix| {
                out.push(WorkflowProblem {
                    code,
                    workflow: name.clone(),
                    step: Some(index),
                    key: Some(key),
                    what,
                    why,
                    fix,
                });
            };
            if let Some(text) = table
                .matrix
                .as_ref()
                .and_then(|axes| axes.get("project"))
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.trim().is_empty())
                && !is_plain_path(text)
                && let Err(error) = Selector::parse(text)
            {
                problem(
                    codes::MATRIX_PROJECT,
                    "matrix",
                    format!(
                        "{at}: the `project` axis of the `matrix`, `{text}`, is not a selector: {error}"
                    ),
                    "`project` is read as the selectors of `for`: `kind:`, `lang:`, `tag:`, `path:`, combined with `&`, `|`, `!`",
                    "correct the selector".to_owned(),
                );
            }
            let Some(text) = &table.when else {
                continue;
            };
            let when = match compile(text) {
                Ok(when) => when,
                Err(error) => {
                    problem(
                        codes::WHEN_SYNTAX,
                        "when",
                        format!("{at}: `when` is not a CEL expression: {}", error.describe()),
                        "`when` is a CEL expression over `env`, `ci`, `git`, `platform`, `workflow`, `matrix` and `affected`, whose result is a bool",
                        "correct the expression, for example `when = \"affected\"` or `when = \"git.branch == 'main'\"`".to_owned(),
                    );
                    continue;
                }
            };
            if !whole {
                continue;
            }
            for (read, position) in when.env_reads() {
                let place = position.map_or_else(String::new, |(line, column)| {
                    format!(" at {line}:{column} of the expression")
                });
                match read {
                    Some(variable) if names.contains(variable.as_str()) => {}
                    Some(variable) => problem(
                        codes::WHEN_ENV,
                        "when",
                        format!(
                            "{at}: `when` reads `env.{variable}`{place}, which `[env]` does not declare in `pass` or `hashed`"
                        ),
                        "an expression sees only the variables the contract declares, so that a secret of the environment can never reach a decision or a log",
                        format!("add `{variable}` to `pass` or `hashed` in `[env]`, or read another name"),
                    ),
                    None => problem(
                        codes::WHEN_ENV,
                        "when",
                        format!(
                            "{at}: `when` reads `env` in a way that names no variable{place}"
                        ),
                        "the names an expression reads are checked before anything runs, so `env` is read only as `env.NAME` or `env[\"NAME\"]`",
                        "write the name of a declared variable as `env.NAME`, or `has(env.NAME)` to test that it is set".to_owned(),
                    ),
                }
            }
        }
    }
    out
}
