//! Capture: the record of a task that ran (DEC-0063 3, 4), made from the files its output
//! globs cover, its two logs and the preimage of its key. Every blob is written (and hashed
//! while it is written) before the record, which the caller writes last.
//!
//! A file that changes under the read, a path or a link a restore would refuse, a file that
//! is not a file, a directory or a link, and the bounds of a record, all fail the capture: the
//! task's state is untouched and nothing is stored.

use std::fs::File;
use std::path::Path;

use codebase_cache::record::{
    ActionResult, Digest, Directory, OutputDirectory, OutputFile, OutputSymlink, Tree,
};
use codebase_cache::store::{Problem, Store, codes, set_preimage};

use super::outputs::{Kind, Limits, TaskOutputs, WalkError, is_leftover, valid_path};

/// Why a capture failed, with its code (`CBK-0608`, or `CBK-0609` for a bound).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) code: &'static str,
    pub(crate) what: String,
}

impl Failure {
    fn failed(what: impl Into<String>) -> Self {
        Self {
            code: codes::CAPTURE_FAILED,
            what: what.into(),
        }
    }

    fn of(problem: &Problem) -> Self {
        // A bound of the store (a log or a file over what a blob may hold) keeps its code; a
        // disk that refuses is a capture that failed.
        if problem.code == codes::LIMITS {
            Self {
                code: codes::LIMITS,
                what: problem.what.clone(),
            }
        } else {
            Self::failed(problem.what.clone())
        }
    }
}

/// The record of a task that succeeded: its files, links and empty directories, its logs and
/// the digest of the preimage of its key.
pub(crate) fn capture(
    store: &Store,
    root: &Path,
    outputs: &TaskOutputs,
    limits: &Limits,
    logs: (&[u8], &[u8]),
    preimage: &[u8],
) -> Result<ActionResult, Failure> {
    let entries = outputs.walk(root, limits).map_err(|error| match error {
        WalkError::Limits(what) => Failure {
            code: codes::LIMITS,
            what,
        },
        WalkError::Unsupported(what) | WalkError::Io(what) => Failure::failed(what),
    })?;
    let mut result = ActionResult::default();
    let mut empty_tree: Option<Digest> = None;
    for entry in entries {
        // The temporary name of a restore that was killed is never an output.
        if is_leftover(&entry.path) {
            continue;
        }
        if !valid_path(&entry.path) {
            return Err(Failure::failed(format!(
                "`{}` is not a path a record can hold",
                entry.path
            )));
        }
        match entry.kind {
            Kind::File { executable, size } => {
                let mut file = File::open(root.join(&entry.path)).map_err(|error| {
                    Failure::failed(format!("`{}` cannot be read: {error}", entry.path))
                })?;
                let digest = store
                    .put_reader(&mut file, limits.bytes)
                    .map_err(|problem| Failure::of(&problem))?;
                if u64::try_from(digest.size_bytes).ok() != Some(size) {
                    return Err(Failure::failed(format!(
                        "`{}` changed while it was read",
                        entry.path
                    )));
                }
                result.output_files.push(OutputFile {
                    path: entry.path,
                    digest: Some(digest),
                    is_executable: executable,
                    ..OutputFile::default()
                });
            }
            Kind::Link { target } => {
                if cfg!(not(unix)) {
                    return Err(Failure::failed(format!(
                        "`{}` is a link, and links are not stored on this system",
                        entry.path
                    )));
                }
                if !outputs.link_stays_inside(&entry.path, &target) {
                    return Err(Failure::failed(format!(
                        "the link `{}` points outside the project",
                        entry.path
                    )));
                }
                result.output_symlinks.push(OutputSymlink {
                    path: entry.path,
                    target,
                    node_properties: None,
                });
            }
            Kind::Dir { empty: true } => {
                let digest = match &empty_tree {
                    Some(digest) => digest.clone(),
                    None => {
                        let tree = Tree {
                            root: Some(Directory::default()),
                            children: Vec::new(),
                        };
                        let digest = store
                            .put_tree(&tree)
                            .map_err(|problem| Failure::of(&problem))?;
                        empty_tree = Some(digest.clone());
                        digest
                    }
                };
                result.output_directories.push(OutputDirectory {
                    path: entry.path,
                    tree_digest: Some(digest),
                    ..OutputDirectory::default()
                });
            }
            Kind::Dir { empty: false } => {}
        }
    }
    result.exit_code = 0;
    result.stdout_digest = Some(
        store
            .put_bytes(logs.0)
            .map_err(|problem| Failure::of(&problem))?,
    );
    result.stderr_digest = Some(
        store
            .put_bytes(logs.1)
            .map_err(|problem| Failure::of(&problem))?,
    );
    let preimage = store
        .put_bytes(preimage)
        .map_err(|problem| Failure::of(&problem))?;
    set_preimage(&mut result, &preimage);
    Ok(result)
}
