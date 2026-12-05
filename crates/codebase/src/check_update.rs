//! `codebase check-update [--json]` (design/04 section 5.5, MIS-0014): is a newer version of
//! a layer available, without changing anything.
//!
//! The command reads `codebase.lock`, finds the latest version of every layer the way an
//! update does (the highest release tag of a `git:` or `gh:` source, the directory as it is for
//! a `path:` source, the branch as it is now for a branch), fetches it into a temporary
//! directory that is removed when the command ends, and compares its tree with the locked
//! one. It writes no file: not in the repository, not in `.codebase/`. A working tree with
//! changes is fine.
//!
//! Exit codes: 0 up to date, 10 a minor or patch update is available, 11 a breaking one, 2 the
//! lock is missing or invalid, 4 `git` is missing or a source cannot be reached, 1 anything
//! else (a layer that cannot be read, a lock that names no release to compare with).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use codebase_template::{LayerSource, Lock, LockedLayer, TemplateError, codes};
use codebase_update::{CheckReport, LayerStatus, is_release_tag, latest_tag};
use codebase_vcs::{GitError, GitErrorKind, list_tags};

use crate::layers::{Failure, Resolver};
use crate::scaffold::{LOCK_FILE, read_text};

/// `codebase check-update`.
pub(crate) fn run(json: bool) -> ExitCode {
    match check(json) {
        Ok(code) => code,
        Err(failure) => failure.report(),
    }
}

/// The source with another reference.
fn with_reference(source: &LayerSource, tag: &str) -> LayerSource {
    match source {
        LayerSource::Path(path) => LayerSource::Path(path.clone()),
        LayerSource::Git {
            gh, repo, subdir, ..
        } => LayerSource::Git {
            gh: *gh,
            repo: repo.clone(),
            subdir: subdir.clone(),
            reference: Some(tag.to_owned()),
        },
    }
}

/// A 40 or 64 digit hexadecimal name: a commit, not a tag or a branch.
fn looks_like_commit(reference: &str) -> bool {
    matches!(reference.len(), 40 | 64) && reference.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The failure of a source that cannot be reached, naming it: exit 4.
fn unreachable_source(entry: &LockedLayer, failure: Failure) -> Failure {
    match failure {
        Failure::Git(error) => Failure::Git(match error.kind {
            GitErrorKind::NotInstalled => error,
            GitErrorKind::NotARepository | GitErrorKind::Failed => GitError {
                kind: error.kind,
                message: format!(
                    "layer `{}` cannot be reached at `{}`: {}",
                    entry.name, entry.source, error.message
                ),
            },
        }),
        // A `path:` directory that is not there is a source that cannot be reached as well.
        Failure::Template(error) if error.diagnostic.code == codes::UNREADABLE => {
            Failure::Git(GitError {
                kind: GitErrorKind::Failed,
                message: format!(
                    "layer `{}` cannot be reached at `{}`: {}",
                    entry.name, entry.source, error.diagnostic.what
                ),
            })
        }
        other @ (Failure::Template(_) | Failure::Invalid(_) | Failure::Message(_)) => other,
    }
}

/// What the lock cannot tell: the latest version of a layer locked at a commit.
fn at_a_commit(entry: &LockedLayer, reference: &str) -> Failure {
    TemplateError::new(
        codes::SOURCE,
        format!(
            "layer `{}` is locked at the commit `{reference}`, so its latest version cannot be told",
            entry.name
        ),
        "the latest version of a layer is its highest release tag (or, for a branch, the branch as it is now); a commit is neither",
        "extend the layer at a tag (`@v1.2.3`) or a branch, then run `codebase lock`",
    )
    .into()
}

/// The latest version of the layers of a lock, found the way `check-update` finds it. Shared
/// with `codebase status --latest`, which asks the same question of one layer at a time.
pub(crate) struct Latest {
    resolver: Resolver,
    /// The release tags of each repository already asked, by URL.
    tags: BTreeMap<String, Vec<String>>,
}

impl Latest {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            resolver: Resolver::new(root),
            tags: BTreeMap::new(),
        }
    }

    /// The layer `entry` against its latest version.
    pub(crate) fn status(&mut self, entry: &LockedLayer) -> Result<LayerStatus, Failure> {
        let source = LayerSource::parse(&entry.source).map_err(|e| Failure::from(e).invalid())?;
        let target = match source.url() {
            Some(url) => {
                if !self.tags.contains_key(&url) {
                    let found = list_tags(&url)
                        .map_err(|error| unreachable_source(entry, Failure::Git(error)))?;
                    self.tags
                        .insert(url.clone(), found.into_iter().map(|t| t.name).collect());
                }
                let names = self.tags.get(&url).map(Vec::as_slice).unwrap_or_default();
                match source.reference() {
                    Some(reference) if is_release_tag(reference) => {
                        with_reference(&source, &latest_tag(&source, names)?)
                    }
                    Some(reference)
                        if looks_like_commit(reference)
                            && !names.iter().any(|name| name == reference) =>
                    {
                        return Err(at_a_commit(entry, reference));
                    }
                    // A branch, or no reference: the branch as it is now.
                    Some(_) | None => source.clone(),
                }
            }
            None => source.clone(),
        };
        let latest = self
            .resolver
            .resolve(&target)
            .map_err(|failure| unreachable_source(entry, failure))?;
        Ok(LayerStatus::new(
            entry.name.clone(),
            entry.source.clone(),
            entry.version.clone(),
            latest.layer.version().to_owned(),
            latest.pin.tree != entry.tree,
        ))
    }
}

fn check(json: bool) -> Result<ExitCode, Failure> {
    let root = std::env::current_dir()
        .map_err(|error| Failure::message(format!("cannot find the current directory: {error}")))?;
    let fix = "run `codebase check-update` at the root of a repository made by `codebase new`";
    let lock =
        Lock::parse(&read_text(&root.join(LOCK_FILE), LOCK_FILE, fix).map_err(Failure::invalid)?)
            .map_err(|e| Failure::from(e).invalid())?;

    let mut latest = Latest::new(root);
    let mut layers = Vec::new();
    for entry in &lock.layers {
        layers.push(latest.status(entry)?);
    }

    let report = CheckReport::new(layers);
    if json {
        print!("{}", report.to_json());
    } else {
        print!("{}", report.to_text());
    }
    Ok(ExitCode::from(report.exit_code()))
}

#[cfg(test)]
mod tests {
    use super::looks_like_commit;

    #[test]
    fn what_looks_like_a_commit() {
        assert!(looks_like_commit(&"a".repeat(40)));
        assert!(looks_like_commit(&"0".repeat(64)));
        assert!(!looks_like_commit("v1.0.0"));
        assert!(!looks_like_commit("main"));
        assert!(!looks_like_commit(&"g".repeat(40)));
        assert!(!looks_like_commit("abc123"));
    }
}
