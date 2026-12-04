//! The declared outputs of a task, matched against the paths it wrote.
//!
//! The rule, also in `docs/observe.md`:
//!
//! - a pattern is matched by `codebase_model::glob_matches`, the workspace's one glob
//!   matcher (`*` inside a segment, `?` one character, `**` any number of segments);
//! - a pattern starting with `/` is relative to the root of the repository, any other to the
//!   task's project directory;
//! - a pattern covers a path when it matches the path or one of its parent directories:
//!   `dist` and `dist/**` both cover `dist/a.js`;
//! - `!pattern` removes what `pattern` covers;
//! - the patterns are read in their order, and the last one that covers a path decides, as in
//!   `.gitignore`;
//! - a pattern the matcher cannot read (`{a,b}`, `[ab]`, `^:outputs`, `@file:`, a `{{ }}`
//!   template, a path that leaves the repository) hides nothing: when a task has one, none of
//!   its writes is hidden by its outputs, and the report names it.

use codebase_model::{glob_matches, join};

/// The `outputs` of a task, as the contract writes them.
#[derive(Clone, Debug, Default)]
pub struct Outputs {
    written: Vec<String>,
    /// Each readable pattern, repository-relative, and whether it removes (`!`).
    rules: Vec<(String, bool)>,
    unreadable: Vec<String>,
}

/// The repository-relative pattern of `pattern` for a task of `project_dir`, and whether it is
/// a `!` pattern; `None` when the matcher cannot read it.
fn readable(project_dir: &str, pattern: &str) -> Option<(String, bool)> {
    let (negated, body) = match pattern.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, pattern),
    };
    let special = ['{', '}', '[', ']', '\\'];
    if body.is_empty() || body.starts_with('^') || body.starts_with('@') || body.contains(special) {
        return None;
    }
    let resolved = match body.strip_prefix('/') {
        Some(rooted) => join(".", rooted)?,
        None => join(project_dir, body)?,
    };
    // `..` that would climb out of the repository is refused by `join`; one that lands on the
    // root names everything, which is no output.
    if resolved == "." {
        return None;
    }
    Some((resolved, negated))
}

impl Outputs {
    /// The repository-relative pattern of `pattern` for a task of `project_dir` (`.`, `..`, `//`
    /// and a leading `/` resolved), and whether it is a `!` pattern; `None` when the matcher
    /// cannot read it. The one normalisation: the matcher and every other reader of a pattern
    /// (the task cache walks what this returns) use it, so that they cannot diverge.
    #[must_use]
    pub fn resolve(project_dir: &str, pattern: &str) -> Option<(String, bool)> {
        readable(project_dir, pattern)
    }

    /// The patterns of a task whose project directory is `project_dir` (repository-relative,
    /// `.` for the root).
    #[must_use]
    pub fn new(project_dir: &str, patterns: &[String]) -> Self {
        let mut rules = Vec::new();
        let mut unreadable = Vec::new();
        for pattern in patterns {
            match readable(project_dir, pattern) {
                Some(rule) => rules.push(rule),
                None => unreadable.push(pattern.clone()),
            }
        }
        Self {
            written: patterns.to_vec(),
            rules,
            unreadable,
        }
    }

    /// Whether the outputs cover the repository-relative `path`. Never when a pattern could not
    /// be read.
    #[must_use]
    pub fn covers(&self, path: &str) -> bool {
        if !self.unreadable.is_empty() {
            return false;
        }
        let mut covered = false;
        for (pattern, negated) in &self.rules {
            if covers(pattern, path) {
                covered = !negated;
            }
        }
        covered
    }

    /// The patterns the matcher cannot read, as written.
    #[must_use]
    pub fn unreadable(&self) -> &[String] {
        &self.unreadable
    }

    /// The patterns as written.
    #[must_use]
    pub fn written(&self) -> &[String] {
        &self.written
    }
}

/// Whether `pattern` matches `path` or one of its parent directories.
fn covers(pattern: &str, path: &str) -> bool {
    if glob_matches(pattern, path) {
        return true;
    }
    path.match_indices('/').any(|(end, _)| {
        path.get(..end)
            .is_some_and(|dir| glob_matches(pattern, dir))
    })
}
