//! The lock and the answers file a repository holds after an update (design/04 sections 5.2
//! and 9): what `codebase new` and `codebase add` would have written for the new layers and the
//! new answers, so that the next update can render its old version and verify it.
//!
//! The hash recorded for a file is the hash of what the layers generate, never of the merged
//! file: that is what makes the next base reproducible.

use std::collections::BTreeMap;

use codebase_template::{
    Answers, AnswersFile, Layer, Lock, LockedLayer, Ownership, ProjectRecord, TemplateError, codes,
    render_kind, render_with, sha256_hex,
};

use crate::Result;
use crate::outcome::Outcome;

/// `codebase.lock` and `.codebase/answers.toml` after an update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookkeeping {
    pub lock: Lock,
    pub record: AnswersFile,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

/// The lock and the answers of `layers` (in order, `locked` being their entries) with
/// `answers`, for the repository that `old_lock` and `old_record` describe.
///
/// Every project of `old_record` is rendered again from its kind. A `seeded` file the layers
/// do not generate (a directory kept by a shape) stays in both, as long as `still_there` says
/// the file exists.
///
/// # Errors
///
/// A template does not render, or a project's layer is not among `layers`.
pub fn bookkeeping(
    layers: &[Layer],
    locked: Vec<LockedLayer>,
    answers: &Answers,
    old_lock: &Lock,
    old_record: &AnswersFile,
    still_there: &dyn Fn(&str) -> bool,
) -> Result<Bookkeeping> {
    let sources: Vec<String> = locked.iter().map(|layer| layer.source.clone()).collect();
    let lists = BTreeMap::from([("extends".to_owned(), sources)]);
    let rendered = render_with(layers, answers, &lists)?;
    let mut lock = Lock::from_render(locked, &rendered);
    // The tools are not the layers': an update moves the layers and leaves the tools as they
    // were, byte for byte once written back.
    lock.tools.clone_from(&old_lock.tools);
    let mut files: BTreeMap<String, String> = rendered
        .files
        .iter()
        .map(|(path, file)| (path.clone(), sha(&file.content)))
        .collect();

    let mut projects = BTreeMap::new();
    for (dir, project) in &old_record.projects {
        let owner = layers
            .iter()
            .find(|layer| layer.name() == project.layer)
            .ok_or_else(|| {
                TemplateError::new(
                    codes::UNKNOWN_KIND,
                    format!(
                        "the project `{dir}` was made by layer `{}`, which is not among the layers of this update",
                        project.layer
                    ),
                    "an update renders every project again from its kind",
                    "keep the layer in `extends`, or remove the project from `.codebase/answers.toml`",
                )
            })?;
        let name = dir.rsplit('/').next().unwrap_or(dir);
        let extra: BTreeMap<String, String> = project
            .answers
            .iter()
            .map(|(key, answer)| (key.clone(), answer.to_string()))
            .collect();
        let output = render_kind(owner, &project.kind, name, answers, &extra)?;
        projects.insert(
            dir.clone(),
            ProjectRecord {
                kind: project.kind.clone(),
                layer: project.layer.clone(),
                answers: output.answers.clone(),
                files: output
                    .files
                    .iter()
                    .map(|(path, file)| (path.clone(), sha(&file.content)))
                    .collect(),
            },
        );
    }

    for (path, file) in &old_lock.files {
        let generated = files.contains_key(path)
            || projects
                .values()
                .any(|project| project.files.contains_key(path));
        if file.ownership == Ownership::Seeded && !generated && still_there(path) {
            lock.files.insert(path.clone(), file.clone());
            if let Some(hash) = old_record.files.get(path) {
                files.insert(path.clone(), hash.clone());
            }
        }
    }
    Ok(Bookkeeping {
        lock,
        record: AnswersFile {
            answers: answers.values().clone(),
            files,
            projects,
            kept: old_record.kept.clone(),
        },
    })
}

/// The tables kept as the owner's after an update (MIS-0047): what `recorded` says, with each
/// file whose keys the update merged set to what that merge found (an empty list drops the
/// file). `outcomes` are those of the paths the update wrote or left.
#[must_use]
pub fn kept_tables(
    recorded: &BTreeMap<String, Vec<String>>,
    outcomes: &[Outcome],
) -> BTreeMap<String, Vec<String>> {
    let mut kept = recorded.clone();
    for outcome in outcomes {
        match &outcome.owned_tables {
            Some(tables) if tables.is_empty() => {
                kept.remove(&outcome.path);
            }
            Some(tables) => {
                kept.insert(outcome.path.clone(), tables.clone());
            }
            None => {}
        }
    }
    kept
}
