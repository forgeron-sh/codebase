//! The two renders of an update: `O` (the locked layers, with the recorded answers, verified
//! against the recorded hashes) and `N` (the target layers, with the new answers).

use std::collections::{BTreeMap, BTreeSet};

use codebase_model::contract::Diagnostic;
use codebase_template::{
    Answers, AnswersFile, Layer, Lock, Ownership, PatchRecord, ProjectRecord, TemplateError, codes,
    render_kind, render_with, sha256_hex,
};

use crate::Result;

/// A file of a render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub content: Vec<u8>,
    pub ownership: Ownership,
    /// The layers that produced the file, the ones that patched it included.
    pub layers: Vec<String>,
    /// The keys that layers patched into the file.
    pub patches: Vec<PatchRecord>,
}

/// The files of a render, by path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rendering {
    pub files: BTreeMap<String, Entry>,
}

/// `O`: the old render and what verifying it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub rendering: Rendering,
    /// The paths whose old version cannot be trusted as a merge base.
    pub two_way: BTreeSet<String>,
    /// One `CBK-0412` per path of `two_way`, sorted by path.
    pub diagnostics: Vec<Diagnostic>,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

fn layer_error(what: String, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::UNKNOWN_KIND,
        what,
        "an update renders the layers the repository was made from and the layers it goes to",
        fix,
    )
}

/// Renders `layers` (in this order) with `answers`, and the kind template of every project
/// of `projects`. `sources` are the sources of the layers, which a template may list as
/// `extends`.
///
/// # Errors
///
/// A template does not render, a project's layer is not among `layers`, or a project's kind
/// does not render into the directory it was added to.
pub fn render_new(
    layers: &[Layer],
    sources: &[String],
    answers: &Answers,
    projects: &BTreeMap<String, ProjectRecord>,
) -> Result<Rendering> {
    let lists = BTreeMap::from([("extends".to_owned(), sources.to_vec())]);
    let rendered = render_with(layers, answers, &lists)?;
    let mut files = BTreeMap::new();
    for (path, file) in rendered.files {
        let mut contributors = file.layers.clone();
        for patch in &file.patches {
            if !contributors.contains(&patch.layer) {
                contributors.push(patch.layer.clone());
            }
        }
        files.insert(
            path,
            Entry {
                content: file.content,
                ownership: file.ownership,
                layers: contributors,
                patches: file.patches,
            },
        );
    }
    for (path, record) in projects {
        let owner = layers
            .iter()
            .find(|layer| layer.name() == record.layer)
            .ok_or_else(|| {
                layer_error(
                    format!(
                        "the project `{path}` was made by layer `{}`, which is not among the layers of this render",
                        record.layer
                    ),
                    "keep the layer in `extends`, or remove the project from `.codebase/answers.toml`",
                )
            })?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let extra: BTreeMap<String, String> = record
            .answers
            .iter()
            .map(|(key, answer)| (key.clone(), answer.to_string()))
            .collect();
        let output = render_kind(owner, &record.kind, name, answers, &extra)?;
        if &output.dir != path {
            return Err(layer_error(
                format!(
                    "the project `{path}` renders into `{}` with layer `{}`",
                    output.dir, record.layer
                ),
                "the kind template must keep the directory its projects were added to",
            ));
        }
        for (file_path, file) in output.files {
            files.insert(
                file_path,
                Entry {
                    content: file.content,
                    ownership: file.ownership,
                    layers: file.layers,
                    patches: file.patches,
                },
            );
        }
    }
    Ok(Rendering { files })
}

fn not_reproduced(path: &str, why: &str, detail: &str) -> Diagnostic {
    Diagnostic::new(
        codes::BASE_NOT_REPRODUCED,
        format!("the base of `{path}` could not be reproduced; {detail}"),
        format!("{why} (design/04 section 5.4)"),
        "update treats this file as two-way: it takes the new version when the file is unchanged and shows both versions when it is not; restore the answers file and the layers as they were to get a three-way merge",
        None,
    )
}

/// Renders the old version (`O`) of a repository and verifies it: `lock` and `record` are the
/// parsed `codebase.lock` and `.codebase/answers.toml`, `layers` the layers as locked (in any
/// order, found by name; a `path:` layer is the directory as it is now).
///
/// A file whose hash differs from the recorded one, or that was recorded and is not rendered
/// any more, is `two_way` with a `CBK-0412`. A `path:` layer whose tree differs from the lock
/// cannot render its old version: every path it contributes to is `two_way`.
///
/// # Errors
///
/// A locked layer is not among `layers`, or a template does not render.
pub fn render_old(lock: &Lock, record: &AnswersFile, layers: &[Layer]) -> Result<Base> {
    render_old_moved(lock, record, layers, &[])
}

/// Like [`render_old`], for layers whose tag was accepted after it moved (`--accept-moved-tag`):
/// what they rendered when the repository was made is not known, so every path they contribute
/// to is `two_way`. `moved` names those layers.
///
/// # Errors
///
/// A locked layer is not among `layers`, or a template does not render.
pub fn render_old_moved(
    lock: &Lock,
    record: &AnswersFile,
    layers: &[Layer],
    moved: &[String],
) -> Result<Base> {
    let mut ordered = Vec::new();
    for locked in &lock.layers {
        let layer = layers
            .iter()
            .find(|layer| layer.name() == locked.name)
            .ok_or_else(|| {
                layer_error(
                    format!("layer `{}` of the lock was not given", locked.name),
                    "fetch every layer of `codebase.lock` at its locked commit",
                )
            })?;
        ordered.push(layer.clone());
    }
    let sources: Vec<String> = lock.layers.iter().map(|l| l.source.clone()).collect();
    let answers = Answers::from_values(record.answers.clone());
    let rendering = render_new(&ordered, &sources, &answers, &record.projects)?;

    let mut found: BTreeMap<String, Diagnostic> = BTreeMap::new();
    for (locked, layer) in lock.layers.iter().zip(&ordered) {
        if moved.contains(&locked.name) {
            for (path, entry) in &rendering.files {
                if entry.layers.contains(&locked.name) {
                    found.insert(
                        path.clone(),
                        not_reproduced(
                            path,
                            "a layer whose tag moved cannot render the version that was locked",
                            &format!(
                                "layer `{}` was accepted with `--accept-moved-tag`, its old content is not known",
                                locked.name
                            ),
                        ),
                    );
                }
            }
        } else if locked.source.starts_with("path:") && layer.tree_hash() != locked.tree {
            for (path, entry) in &rendering.files {
                if entry.layers.contains(&locked.name) {
                    found.insert(
                        path.clone(),
                        not_reproduced(
                            path,
                            "a layer that is a local directory cannot render its old version once the directory changed",
                            &format!(
                                "layer `{}` is `{}` and its content differs from the locked tree",
                                locked.name, locked.source
                            ),
                        ),
                    );
                }
            }
        }
    }
    let mut recorded: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, hash) in &record.files {
        recorded.insert(path, hash);
    }
    for project in record.projects.values() {
        for (path, hash) in &project.files {
            recorded.insert(path, hash);
        }
    }
    let paths: BTreeSet<&str> = recorded
        .keys()
        .copied()
        .chain(rendering.files.keys().map(String::as_str))
        .collect();
    for path in paths {
        if found.contains_key(path) {
            continue;
        }
        let rendered = rendering.files.get(path).map(|entry| sha(&entry.content));
        let recorded = recorded.get(path).copied();
        if rendered.as_deref() != recorded {
            found.insert(
                path.to_owned(),
                not_reproduced(
                    path,
                    "the old render is a merge base only when it matches the hash recorded when the repository was made",
                    &format!(
                        "recorded {}, rendered {}",
                        recorded.unwrap_or("none"),
                        rendered.as_deref().unwrap_or("none")
                    ),
                ),
            );
        }
    }
    Ok(Base {
        rendering,
        two_way: found.keys().cloned().collect(),
        diagnostics: found.into_values().collect(),
    })
}
