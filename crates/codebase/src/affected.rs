//! `--affected --base <rev>` of `codebase plan` and `codebase run` (MIS-0039, `docs/plan.md`,
//! "Affected tasks"): what changed from the merge base of `<rev>` and `HEAD` to the working
//! tree, and the repository at that merge base, read with `git` through `codebase-vcs` with no
//! checkout and no network. Which tasks the change reaches is decided by the pure
//! `codebase_plan::plan_affected`.
//!
//! A shallow clone that lacks what the comparison needs is an error (CBK-0701, exit 4), never
//! "nothing changed" and never a silent "everything changed".

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Contract, Date, parse};
use codebase_ecosystems::build_workspace;
use codebase_model::{CONTRACT_FILE, FileSource, Workspace, codes as model_codes};
use codebase_plan::{Error, Source, codes, workflow_errors};
use codebase_template::Lock;
use codebase_vcs::{GitError, GitSource, changed_paths, commit_of, is_shallow, merge_base};

use crate::check::contract_of;
use crate::extends::{Fragment, LOCK_FILE, merge_fragments};
use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT};

/// What the change is.
pub(crate) struct Gathered {
    pub(crate) merge_base: String,
    pub(crate) head: String,
    pub(crate) changed: Vec<String>,
}

/// The repository at the merge base, as `codebase plan` would read it there.
pub(crate) struct AtBase {
    pub(crate) contract: Contract,
    pub(crate) text: String,
    pub(crate) workspace: Workspace,
}

/// The repository at the merge base, or why every task is affected (rule 6).
pub(crate) enum Loaded {
    Repository(Box<AtBase>),
    Everything(String),
}

const FETCH: &str = "fetch the history the comparison needs: `fetch-depth: 0` in the `actions/checkout` step of GitHub Actions, or `git fetch --unshallow` (or fetch the revision with enough depth, `git fetch --deepen=<n> origin <rev>`)";

fn report(error: &Error, exit: u8) -> ExitCode {
    crate::print::stderr(&error.render());
    ExitCode::from(exit)
}

fn unreadable(git: &GitError) -> ExitCode {
    report(
        &Error::new(
            codes::CHANGE_UNREADABLE,
            format!("the change cannot be read: {}", git.message),
            "`--affected` reads the change with `git`: the commit of `HEAD`, the merge base, the changed paths and the files at the merge base",
            "run `git status` and `git log -1` in this directory to see what fails",
            None,
        ),
        EXIT_ENVIRONMENT,
    )
}

/// The change from the merge base of `rev` and `HEAD` to the working tree. An error is
/// printed, with the exit code of `codebase plan`.
pub(crate) fn gather(rev: &str) -> Result<Gathered, ExitCode> {
    let dir = Path::new(".");
    let head = match commit_of(dir, "HEAD") {
        Ok(Some(head)) => head,
        Ok(None) => {
            return Err(report(
                &Error::new(
                    codes::CHANGE_UNREADABLE,
                    "the change cannot be read: `HEAD` points to no commit",
                    "`--affected` compares `HEAD` and the working tree with the merge base of `--base` and `HEAD`",
                    "make a first commit",
                    None,
                ),
                EXIT_ENVIRONMENT,
            ));
        }
        Err(error) => return Err(unreadable(&error)),
    };
    let shallow = is_shallow(dir).map_err(|error| unreadable(&error))?;
    let base = match commit_of(dir, rev).map_err(|error| unreadable(&error))? {
        Some(base) => base,
        None if shallow => {
            return Err(report(
                &Error::new(
                    codes::SHALLOW,
                    format!("`--base {rev}`: this shallow clone does not have the revision"),
                    "the history of a shallow clone is cut: what changed since a revision it does not hold cannot be known, and neither \"nothing\" nor \"everything\" would be true",
                    FETCH,
                    None,
                ),
                EXIT_ENVIRONMENT,
            ));
        }
        None => {
            return Err(report(
                &Error::new(
                    codes::UNKNOWN_BASE,
                    format!("`--base {rev}` names no commit of this repository"),
                    "`--base` is a revision `git rev-parse` reads: a sha, a branch, `origin/main`, a tag",
                    "correct the revision, or fetch it (`git fetch origin <branch>`)",
                    None,
                ),
                EXIT_CONTRACT,
            ));
        }
    };
    let merge_base = match merge_base(dir, &base, &head).map_err(|error| unreadable(&error))? {
        Some(found) => found,
        None if shallow => {
            return Err(report(
                &Error::new(
                    codes::SHALLOW,
                    format!(
                        "`--base {rev}`: this shallow clone does not have the merge base of the revision and `HEAD`"
                    ),
                    "the history of a shallow clone is cut: both tips are there, but not the commit they share, and the change is read from it",
                    FETCH,
                    None,
                ),
                EXIT_ENVIRONMENT,
            ));
        }
        None => {
            return Err(report(
                &Error::new(
                    codes::UNRELATED,
                    format!("`--base {rev}` and `HEAD` have no common ancestor"),
                    "the change is read from the merge base of the two, and unrelated histories have none",
                    "give a revision of the history of `HEAD` (the branch it was made from)",
                    None,
                ),
                EXIT_ENVIRONMENT,
            ));
        }
    };
    let changed = changed_paths(dir, &merge_base).map_err(|error| unreadable(&error))?;
    Ok(Gathered {
        merge_base,
        head,
        changed,
    })
}

/// The `[[layer]]` entries of a lock text; an absent lock has none.
fn layers(text: Option<&str>) -> Option<Vec<codebase_template::LockedLayer>> {
    match text {
        None => Some(Vec::new()),
        Some(text) => Lock::parse(text).ok().map(|lock| lock.layers),
    }
}

/// The texts of the merge: the fragments of the layers, then `text` as `codebase.toml`.
pub(crate) fn sources<'a>(fragments: &'a [Fragment], text: &'a str) -> Vec<Source<'a>> {
    let mut out: Vec<Source<'a>> = fragments
        .iter()
        .map(|fragment| Source {
            layer: Some(fragment.layer.as_str()),
            file: fragment.path.as_str(),
            text: fragment.text.as_str(),
        })
        .collect();
    out.push(Source {
        layer: None,
        file: CONTRACT_FILE,
        text,
    });
    out
}

/// The first problem of a list, for a reason.
fn first<T>(items: &[T], show: impl Fn(&T) -> String) -> String {
    items
        .first()
        .map_or_else(String::new, |item| format!(": {}", show(item)))
}

/// The repository at the merge base `merge_base`, read from the object database: its
/// `codebase.toml`, merged with the layers of `HEAD` (`fragments`) when `extends` and the
/// `[[layer]]` entries of `codebase.lock` are the same at both (the lock pins each layer by
/// its content, DEC-0015), and its workspace model. `head_text` is `codebase.toml` at `HEAD`.
/// A merge base whose plan cannot be computed is [`Loaded::Everything`]; a failure of `git` is
/// printed, with exit 4.
pub(crate) fn load_base(
    merge_base: &str,
    head_text: &str,
    fragments: &[Fragment],
    now: Date,
) -> Result<Loaded, ExitCode> {
    let everything = |why: String| Ok(Loaded::Everything(why));
    let source =
        GitSource::at_commit(Path::new("."), merge_base).map_err(|error| unreadable(&error))?;
    let text = match source.read(CONTRACT_FILE) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                return everything(format!("`{CONTRACT_FILE}` at the merge base is not UTF-8"));
            }
        },
        Err(error) if error.not_found => {
            return everything(format!(
                "`{CONTRACT_FILE}` does not exist at the merge base"
            ));
        }
        Err(error) => {
            return Err(unreadable(&GitError {
                kind: codebase_vcs::GitErrorKind::Failed,
                message: error.message,
            }));
        }
    };
    let own = match contract_of(&text, now) {
        Ok(own) => own,
        Err(diagnostics) => {
            return everything(format!(
                "`{CONTRACT_FILE}` at the merge base is not valid{}",
                first(&diagnostics, |d| format!("error[{}]: {}", d.code, d.what))
            ));
        }
    };
    let head_extends = parse(head_text).map(|c| c.extends).unwrap_or_default();
    if own.extends != head_extends {
        return everything("`extends` differs between the merge base and HEAD".to_owned());
    }
    let head_lock = match fs::read_to_string(LOCK_FILE) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => return everything(format!("`{LOCK_FILE}` cannot be read")),
    };
    let base_lock = match source.read(LOCK_FILE) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) if error.not_found => None,
        Err(error) => {
            return Err(unreadable(&GitError {
                kind: codebase_vcs::GitErrorKind::Failed,
                message: error.message,
            }));
        }
    };
    match (layers(head_lock.as_deref()), layers(base_lock.as_deref())) {
        (Some(head), Some(base)) if head == base => {}
        (Some(_), Some(_)) => {
            return everything(format!(
                "the `[[layer]]` entries of `{LOCK_FILE}` differ between the merge base and HEAD"
            ));
        }
        (None, _) | (_, None) => {
            return everything(format!(
                "the `[[layer]]` entries of `{LOCK_FILE}` cannot be read at the merge base or at HEAD"
            ));
        }
    }
    let contract = match merge_fragments(own, fragments) {
        Ok(contract) => contract,
        Err(diagnostics) => {
            return everything(format!(
                "`{CONTRACT_FILE}` at the merge base cannot be merged with its layers{}",
                first(&diagnostics, |d| format!("error[{}]: {}", d.code, d.what))
            ));
        }
    };
    let problems = workflow_errors(&contract, &sources(fragments, &text));
    if !problems.is_empty() {
        return everything(format!(
            "the workflows at the merge base are not valid{}",
            first(&problems, |e| format!("error[{}]: {}", e.code, e.what))
        ));
    }
    match build_workspace(&contract, Some(&text), &source) {
        Ok(workspace) => Ok(Loaded::Repository(Box::new(AtBase {
            contract,
            text,
            workspace,
        }))),
        Err(diagnostics) => {
            if let Some(failure) = diagnostics.iter().find(|d| d.code == model_codes::SOURCE) {
                return Err(unreadable(&GitError {
                    kind: codebase_vcs::GitErrorKind::Failed,
                    message: failure.what.clone(),
                }));
            }
            everything(format!(
                "the workspace model at the merge base cannot be built{}",
                first(&diagnostics, |d| format!("error[{}]: {}", d.code, d.what))
            ))
        }
    }
}
