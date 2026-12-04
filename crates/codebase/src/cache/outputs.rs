//! The output paths of a task, found on the disk without following a link (DEC-0063 1, 4), and
//! the rules that keep a restore inside the repository.
//!
//! A task's `outputs` are matched as `codebase observe` matches them (`codebase_observe::Outputs`:
//! `/` is the root of the repository, a pattern covers a path when it matches the path or one of
//! its parent directories, `!` removes). To find what they cover, only the directories each
//! pattern starts in (its literal leading components) are walked, never the whole repository, and
//! never `.git`.
//!
//! Nothing here follows a link: a link is an entry like a file, with its target as a string.

use std::fs;
use std::path::Path;

use codebase_model::join;
use codebase_observe::Outputs;

/// What an output path is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    File {
        executable: bool,
        size: u64,
    },
    /// A symbolic link and its target as written.
    Link {
        target: String,
    },
    /// A directory; `empty` when it holds nothing at all.
    Dir {
        empty: bool,
    },
}

/// A path the outputs cover, relative to the root of the repository, `/` separated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) path: String,
    pub(crate) kind: Kind,
}

/// Why the outputs could not be listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WalkError {
    /// More files or bytes than a record may hold: says which bound.
    Limits(String),
    /// A path or a file the record cannot hold (a name that is not UTF-8, a socket).
    Unsupported(String),
    /// The disk refused.
    Io(String),
}

/// The bounds of a record (DEC-0063 4).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) files: usize,
    pub(crate) bytes: u64,
}

impl Limits {
    /// 100,000 entries and 4 GiB; a debug build reads `CODEBASE_TEST_CACHE_MAX_FILES`, so that a
    /// small bound can be tested.
    pub(crate) fn record() -> Self {
        Self {
            files: test_files().unwrap_or(100_000),
            bytes: 4 * 1024 * 1024 * 1024,
        }
    }

    /// No bound: what is deleted is not stored.
    pub(crate) fn none() -> Self {
        Self {
            files: usize::MAX,
            bytes: u64::MAX,
        }
    }
}

/// The bound on files a debug build is told for its tests (`CODEBASE_TEST_CACHE_MAX_FILES`).
#[cfg(debug_assertions)]
fn test_files() -> Option<usize> {
    std::env::var("CODEBASE_TEST_CACHE_MAX_FILES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
}

#[cfg(not(debug_assertions))]
fn test_files() -> Option<usize> {
    None
}

/// The outputs of one task.
pub(crate) struct TaskOutputs {
    project_dir: String,
    outputs: Outputs,
    /// The directories (repository-relative) the walks start in, none under another.
    starts: Vec<String>,
    /// A pattern is all of the project directory, or of one that holds it.
    everything: bool,
    /// Why the patterns can never be cached, whatever the disk holds.
    refusal: Option<String>,
    /// The directory of the store, repository-relative, when it is inside the repository.
    store: Option<String>,
}

/// The name a restore gives a file while it is written beside its place.
pub(crate) const LEFTOVER: &str = ".codebase-restore-";

/// Whether `path` is the temporary name of a restore (one a killed process left).
pub(crate) fn is_leftover(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with(LEFTOVER))
}

/// Whether `name` names `.git`: on a file system that ignores case, a trailing dot or space, or
/// that has short names (`GIT~1`), other spellings name the same directory, so all of them do.
fn is_git_name(name: &str) -> bool {
    let name = name.trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case("git~1")
}

/// Whether a component of `path` is `.git` (in any spelling of [`is_git_name`]).
fn in_git(path: &str) -> bool {
    path.split('/').any(is_git_name)
}

/// The repository-relative pattern a readable `pattern` of a task of `project_dir` is.
fn resolved(project_dir: &str, pattern: &str) -> Option<String> {
    Outputs::resolve(project_dir, pattern).map(|(path, _)| path)
}

/// Whether a component of `dir` is read as a glob, or as anything but a name, by a matcher.
fn has_glob(dir: &str) -> bool {
    dir.split('/').any(|part| {
        part.contains(['*', '?', '[', ']', '{', '}', '\\']) || part.starts_with(['!', '^', '@'])
    })
}

/// The literal leading components of a repository-relative pattern.
fn literal_start(pattern: &str) -> String {
    let literal: Vec<&str> = pattern
        .split('/')
        .take_while(|part| !part.contains(['*', '?']))
        .collect();
    literal.join("/")
}

/// Whether `outer` is `inner` or one of its parent directories.
fn is_prefix(outer: &str, inner: &str) -> bool {
    outer == "."
        || outer == inner
        || inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
}

impl TaskOutputs {
    /// The outputs `patterns` of a task whose project directory is `project_dir`
    /// (repository-relative, `.` for the root).
    pub(crate) fn new(project_dir: &str, patterns: &[String]) -> Self {
        let outputs = Outputs::new(project_dir, patterns);
        let mut starts: Vec<String> = patterns
            .iter()
            .filter(|pattern| !pattern.starts_with('!'))
            .filter_map(|pattern| resolved(project_dir, pattern))
            .map(|pattern| literal_start(&pattern))
            .map(|start| {
                if start.is_empty() {
                    ".".to_owned()
                } else {
                    start
                }
            })
            .collect();
        // A pattern that is all of a directory that holds the project directory: `**`, `/**`.
        let everything = patterns
            .iter()
            .filter(|pattern| !pattern.starts_with('!'))
            .filter_map(|pattern| resolved(project_dir, pattern))
            .any(|pattern| {
                let start = literal_start(&pattern);
                let tail = pattern
                    .strip_prefix(start.as_str())
                    .unwrap_or(&pattern)
                    .trim_start_matches('/');
                let outer = if start.is_empty() {
                    "."
                } else {
                    start.as_str()
                };
                (tail == "**" || tail == "**/*") && is_prefix(outer, project_dir)
            });
        starts.sort();
        starts.dedup();
        let all = starts.clone();
        starts.retain(|start| {
            !all.iter()
                .any(|other| other != start && is_prefix(other, start))
        });
        Self {
            project_dir: project_dir.to_owned(),
            outputs,
            starts,
            everything,
            refusal: refusal(project_dir, patterns),
            store: None,
        }
    }

    /// The patterns the matcher cannot read, as written.
    pub(crate) fn unreadable(&self) -> &[String] {
        self.outputs.unreadable()
    }

    /// Tells the outputs where the store is (repository-relative), so that nothing in it is
    /// walked, deleted, captured or restored.
    pub(crate) fn set_store(&mut self, store: Option<String>) {
        self.store = store;
    }

    /// Why these outputs are never cached, when the patterns or the disk say so: they start with
    /// a wildcard, start inside `.git`, inside the store, or inside a nested repository.
    pub(crate) fn guard(&self, root: &Path) -> Option<String> {
        if let Some(why) = &self.refusal {
            return Some(why.clone());
        }
        if let Some(store) = &self.store
            && self
                .starts
                .iter()
                .any(|start| is_prefix(store, start) || is_prefix(start, store))
        {
            return Some("its outputs are, or hold, the directory of the cache store".to_owned());
        }
        for start in &self.starts {
            let mut so_far = String::new();
            for part in start.split('/').filter(|part| *part != ".") {
                if !so_far.is_empty() {
                    so_far.push('/');
                }
                so_far.push_str(part);
                if root.join(&so_far).join(".git").symlink_metadata().is_ok() {
                    return Some(format!(
                        "its outputs start inside a nested git repository (`{}`)",
                        codebase_store::escape_control(&so_far)
                    ));
                }
            }
        }
        None
    }

    /// Whether a restore or a walk must leave `path` alone: a `.git` among its components, the
    /// store, or a nested git repository (a directory below the root that holds its own `.git`).
    pub(crate) fn shielded(&self, root: &Path, path: &str) -> bool {
        if in_git(path) {
            return true;
        }
        if self
            .store
            .as_ref()
            .is_some_and(|store| is_prefix(store, path))
        {
            return true;
        }
        let mut so_far = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            if !so_far.is_empty() {
                so_far.push('/');
            }
            so_far.push_str(part);
            if root.join(&so_far).join(".git").symlink_metadata().is_ok() {
                return true;
            }
        }
        false
    }

    /// Whether a pattern is all of the project directory, or of a directory that holds it.
    pub(crate) fn covers_everything(&self) -> bool {
        self.everything
    }

    /// Whether the task declares no output.
    pub(crate) fn is_empty(&self) -> bool {
        self.outputs.written().is_empty()
    }

    /// Whether the outputs cover the repository-relative `path`.
    pub(crate) fn covers(&self, path: &str) -> bool {
        self.outputs.covers(path)
    }

    /// Whether another task's outputs may claim a path this task's do: the directories the
    /// patterns start in are the same or one is inside the other. A conservative test: two
    /// patterns that never match the same path but start in the same directory overlap.
    pub(crate) fn overlaps(&self, other: &Self) -> bool {
        self.starts.iter().any(|a| {
            other
                .starts
                .iter()
                .any(|b| is_prefix(a, b) || is_prefix(b, a))
        })
    }

    /// The directory a link at `path` may point inside: the project of the task, or, for an
    /// output outside it (a pattern that starts with `/`), the directory the pattern starts in.
    fn region(&self, path: &str) -> String {
        if self.project_dir == "." || is_prefix(&self.project_dir, path) {
            return self.project_dir.clone();
        }
        self.starts
            .iter()
            .filter(|start| is_prefix(start, path))
            .max_by_key(|start| start.len())
            .cloned()
            .unwrap_or_else(|| ".".to_owned())
    }

    /// Whether a link at `path` with `target` stays inside the project: a relative target that
    /// resolves, from the directory of the link, inside [`TaskOutputs::region`].
    pub(crate) fn link_stays_inside(&self, path: &str, target: &str) -> bool {
        if target.is_empty() || target.starts_with('/') || target.contains(['\\', '\0']) {
            return false;
        }
        // A drive or a scheme: `C:`, as well as anything that is not a plain relative target.
        if target
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'))
        {
            return false;
        }
        let parent = path.rsplit_once('/').map_or(".", |(parent, _)| parent);
        let Some(resolved) = join(parent, target) else {
            return false;
        };
        is_prefix(&self.region(path), &resolved)
    }

    /// Every path the outputs cover that exists now, in the order of a walk (a directory
    /// before what it holds, names sorted), never following a link.
    pub(crate) fn walk(&self, root: &Path, limits: &Limits) -> Result<Vec<Entry>, WalkError> {
        let mut entries = Vec::new();
        let mut bytes = 0_u64;
        for start in &self.starts {
            plain_ancestors(root, start)?;
            self.visit(root, start, limits, &mut entries, &mut bytes)?;
        }
        Ok(entries)
    }

    fn visit(
        &self,
        root: &Path,
        path: &str,
        limits: &Limits,
        entries: &mut Vec<Entry>,
        bytes: &mut u64,
    ) -> Result<(), WalkError> {
        let full = if path == "." {
            root.to_path_buf()
        } else {
            root.join(path)
        };
        let meta = match fs::symlink_metadata(&full) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(WalkError::Io(format!("`{path}`: {error}"))),
        };
        let file_type = meta.file_type();
        // One rule for the capture, the clean start and the stale removal of a hit: what is in
        // `.git`, in the store or in a nested repository is nobody's output.
        if path != "." {
            if in_git(path)
                || self
                    .store
                    .as_ref()
                    .is_some_and(|store| is_prefix(store, path))
            {
                return Ok(());
            }
            if file_type.is_dir() && full.join(".git").symlink_metadata().is_ok() {
                return Ok(());
            }
            // The dependencies of a project are never a build's output, unless a pattern starts
            // in them and says so.
            if file_type.is_dir()
                && path.rsplit('/').next() == Some("node_modules")
                && !self.starts.iter().any(|start| is_prefix(path, start))
            {
                return Ok(());
            }
        }
        let covered = path != "." && self.covers(path);
        if file_type.is_symlink() {
            if covered {
                let target = fs::read_link(&full)
                    .map_err(|error| WalkError::Io(format!("`{path}`: {error}")))?;
                let target = target.to_str().ok_or_else(|| {
                    WalkError::Unsupported(format!("the target of the link `{path}` is not UTF-8"))
                })?;
                push(
                    entries,
                    limits,
                    Entry {
                        path: path.to_owned(),
                        kind: Kind::Link {
                            target: target.to_owned(),
                        },
                    },
                )?;
            }
            return Ok(());
        }
        if file_type.is_dir() {
            let mut children = Vec::new();
            for child in
                fs::read_dir(&full).map_err(|error| WalkError::Io(format!("`{path}`: {error}")))?
            {
                let child = child.map_err(|error| WalkError::Io(format!("`{path}`: {error}")))?;
                let name = child.file_name();
                let Some(name) = name.to_str() else {
                    return Err(WalkError::Unsupported(format!(
                        "a name in `{path}` is not UTF-8: {}",
                        name.to_string_lossy()
                    )));
                };
                if is_git_name(name) {
                    continue;
                }
                children.push(name.to_owned());
            }
            children.sort();
            if covered {
                push(
                    entries,
                    limits,
                    Entry {
                        path: path.to_owned(),
                        kind: Kind::Dir {
                            empty: children.is_empty(),
                        },
                    },
                )?;
            }
            for name in children {
                let child = if path == "." {
                    name
                } else {
                    format!("{path}/{name}")
                };
                self.visit(root, &child, limits, entries, bytes)?;
            }
            return Ok(());
        }
        if !covered {
            return Ok(());
        }
        if !file_type.is_file() {
            return Err(WalkError::Unsupported(format!(
                "`{path}` is not a file, a directory or a link"
            )));
        }
        *bytes = bytes.saturating_add(meta.len());
        if *bytes > limits.bytes {
            return Err(WalkError::Limits(format!(
                "the outputs are over the bound of {} bytes",
                limits.bytes
            )));
        }
        push(
            entries,
            limits,
            Entry {
                path: path.to_owned(),
                kind: Kind::File {
                    executable: is_executable(&meta),
                    size: meta.len(),
                },
            },
        )
    }
}

/// Refuses a link among the directories above `path`: the system would follow it, and the
/// walk would reach files outside the repository's own tree.
fn plain_ancestors(root: &Path, path: &str) -> Result<(), WalkError> {
    let mut so_far = String::new();
    let parts: Vec<&str> = path.split('/').collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        if *part == "." {
            continue;
        }
        if !so_far.is_empty() {
            so_far.push('/');
        }
        so_far.push_str(part);
        match fs::symlink_metadata(root.join(&so_far)) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(WalkError::Unsupported(format!(
                    "`{so_far}` is a link: what is below it is neither stored nor deleted"
                )));
            }
            Ok(_) => {}
            // Nothing there: nothing to walk.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(WalkError::Io(format!("`{so_far}`: {error}"))),
        }
    }
    Ok(())
}

fn push(entries: &mut Vec<Entry>, limits: &Limits, entry: Entry) -> Result<(), WalkError> {
    if entries.len() >= limits.files {
        return Err(WalkError::Limits(format!(
            "the outputs are over the bound of {} files",
            limits.files
        )));
    }
    entries.push(entry);
    Ok(())
}

#[cfg(unix)]
fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &fs::Metadata) -> bool {
    false
}

/// Whether `path` is a path a record may name and a restore may write: relative, `/`
/// separated, no empty, `.` or `..` component, no backslash, drive or control character, and not
/// inside `.git`.
pub(crate) fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && !in_git(path)
}

/// Why `patterns`, whatever the disk holds, can never be cached: one that starts with a wildcard
/// would let a hit delete files it does not own, one that starts inside `.git` would delete the
/// repository.
fn refusal(project_dir: &str, patterns: &[String]) -> Option<String> {
    for pattern in patterns.iter().filter(|pattern| !pattern.starts_with('!')) {
        // The name of the project directory is part of every pattern the walk and the matcher
        // read: a glob character in it would name other directories.
        if has_glob(project_dir) && resolved(project_dir, pattern).is_some() {
            return Some("the directory of the project has glob characters in its name".to_owned());
        }
        // Every rule judges the pattern the walk uses: resolved against the project and the
        // repository, with `.`, `..` and `//` gone. A pattern that cannot be read is told apart
        // elsewhere.
        let Some(path) = resolved(project_dir, pattern) else {
            continue;
        };
        // A pattern written for the project is judged from the project; one that starts with `/`,
        // or that climbs out of the project, from the root of the repository.
        let judged = if pattern.starts_with('/') || project_dir == "." {
            path.as_str()
        } else {
            path.strip_prefix(project_dir)
                .and_then(|rest| rest.strip_prefix('/'))
                .unwrap_or(&path)
        };
        if judged
            .split('/')
            .next()
            .is_some_and(|first| first.contains(['*', '?']))
        {
            return Some(format!(
                "outputs must start with a literal directory: `{}`",
                codebase_store::escape_control(pattern)
            ));
        }
        if in_git(&literal_start(&path)) {
            return Some(format!(
                "its outputs are inside `.git`: `{}`",
                codebase_store::escape_control(pattern)
            ));
        }
    }
    None
}

/// The first of `others` whose outputs overlap `outputs`.
pub(crate) fn overlapping<'a>(
    outputs: &TaskOutputs,
    others: impl Iterator<Item = (&'a str, &'a TaskOutputs)>,
) -> Option<&'a str> {
    if outputs.is_empty() {
        return None;
    }
    others
        .filter(|(_, other)| !other.is_empty())
        .find(|(_, other)| outputs.overlaps(other))
        .map(|(id, _)| id)
}
