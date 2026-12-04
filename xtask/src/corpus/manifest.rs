//! `tests/corpus/<name>/corpus.toml`: one repository of the corpus, pinned (MIS-0057 C1).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::Result;

/// The licences a repository of the corpus may have (C1): permissive ones only. An `OR`
/// expression passes when one of its alternatives is here (the code may be taken under it), an
/// `AND` expression when every term is.
pub(crate) const PERMISSIVE: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "0BSD",
    "Unlicense",
    "Zlib",
];

/// The ecosystems the harness knows.
const ECOSYSTEMS: &[&str] = &["npm", "bun", "cargo"];

/// A `corpus.toml`, as written.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    /// The name of the directory that holds the file.
    pub name: String,
    /// The clone URL (`https://`; a local path only in the harness's own tests).
    pub url: String,
    /// The SPDX expression of the licence of the repository at `start`.
    pub licence: String,
    /// The files of the repository, at `start`, that state the licence (the source of
    /// `licence`); the harness checks that they exist there.
    pub licence_files: Vec<String>,
    /// The ecosystems of the repository: `npm`, `bun`, `cargo`.
    pub ecosystems: Vec<String>,
    /// True when the overlay declares several projects with dependencies between them, so that
    /// `dep_projects` and `--affected` are exercised; the harness checks that the workspace
    /// model has at least one edge.
    #[serde(default)]
    pub several_projects: bool,
    /// The workflow of the overlay the harness runs.
    pub workflow: String,
    /// The pinned commit: the first one replayed.
    pub start: String,
    /// How many commits follow `start` in the replay.
    pub replay: usize,
    /// The commits that follow `start` on the first-parent history of the default branch, in
    /// order, oldest first: `replay` of them.
    pub commits: Vec<String>,
    /// Globs (relative to the root of the repository) of output files that are declared not
    /// reproducible (`design/06` §15): excluded from every comparison, and named in the report.
    #[serde(default)]
    pub non_reproducible: Vec<String>,
    /// Why the repository is in the corpus (one sentence, for `research/corpus-repositories.md`).
    pub why: String,
}

/// A repository of the corpus: its manifest and the directory of its overlay.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub manifest: Manifest,
    pub overlay: PathBuf,
}

fn is_full_id(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Whether an SPDX expression is permissive by the rule of [`PERMISSIVE`].
pub(crate) fn licence_is_permissive(expression: &str) -> bool {
    let expression = expression.trim();
    if expression.is_empty() || expression.contains('(') || expression.contains(')') {
        return false;
    }
    expression.split(" OR ").any(|alternative| {
        alternative
            .split(" AND ")
            .all(|term| PERMISSIVE.contains(&term.trim()))
    })
}

/// Reads `<dir>/corpus.toml`.
pub(crate) fn read(dir: &Path) -> Result<Entry> {
    let path = dir.join("corpus.toml");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("{}: cannot be read: {error}", path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(Entry {
        manifest,
        overlay: dir.join("overlay"),
    })
}

/// The problems of one manifest that can be seen without the network (J1): the name, the ids,
/// the licence, the ecosystems, the overlay. The contract of the overlay is checked by the
/// caller with `codebase check --contract`.
pub(crate) fn problems(dir: &Path, entry: &Entry) -> Vec<String> {
    let manifest = &entry.manifest;
    let mut out = Vec::new();
    let dir_name = dir.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if manifest.name != dir_name {
        out.push(format!(
            "`name` is `{}`, the directory is `{dir_name}`",
            manifest.name
        ));
    }
    if manifest.url.trim().is_empty() {
        out.push("`url` is empty".to_owned());
    }
    if !is_full_id(&manifest.start) {
        out.push(format!(
            "`start` is not a full commit id (40 lower-case hex): `{}`",
            manifest.start
        ));
    }
    if manifest.replay == 0 {
        out.push("`replay` is 0: at least one commit follows `start`".to_owned());
    }
    if manifest.commits.len() != manifest.replay {
        out.push(format!(
            "`replay` is {} but `commits` lists {}",
            manifest.replay,
            manifest.commits.len()
        ));
    }
    let mut seen = BTreeSet::new();
    seen.insert(manifest.start.as_str());
    for id in &manifest.commits {
        if !is_full_id(id) {
            out.push(format!(
                "`commits` holds `{id}`, not a full commit id (40 lower-case hex)"
            ));
        }
        if !seen.insert(id.as_str()) {
            out.push(format!("`commits` lists `{id}` twice (or it is `start`)"));
        }
    }
    if !licence_is_permissive(&manifest.licence) {
        out.push(format!(
            "`licence` `{}` is not permissive (allowed: {})",
            manifest.licence,
            PERMISSIVE.join(", ")
        ));
    }
    if manifest.licence_files.is_empty() {
        out.push("`licence_files` is empty: name the file that states the licence".to_owned());
    }
    if manifest.ecosystems.is_empty() {
        out.push("`ecosystems` is empty".to_owned());
    }
    for ecosystem in &manifest.ecosystems {
        if !ECOSYSTEMS.contains(&ecosystem.as_str()) {
            out.push(format!(
                "`ecosystems` holds `{ecosystem}` (known: {})",
                ECOSYSTEMS.join(", ")
            ));
        }
    }
    if manifest.workflow.trim().is_empty() {
        out.push("`workflow` is empty".to_owned());
    }
    if manifest.why.trim().is_empty() {
        out.push("`why` is empty".to_owned());
    }
    if !entry.overlay.join("codebase.toml").is_file() {
        out.push("`overlay/codebase.toml` is missing".to_owned());
    }
    if entry.overlay.join(".git").exists() {
        out.push("`overlay/.git` exists: an overlay is files, never a repository".to_owned());
    }
    out
}

/// Whether a repository mixes TypeScript or JavaScript and Rust.
pub(crate) fn is_mixed(manifest: &Manifest) -> bool {
    let has = |name: &str| manifest.ecosystems.iter().any(|e| e == name);
    has("cargo") && (has("npm") || has("bun"))
}

/// The problems of the corpus as a whole (C1): its size and its mix.
pub(crate) fn corpus_problems(entries: &[Entry]) -> Vec<String> {
    let mut out = Vec::new();
    if entries.len() < 15 {
        out.push(format!(
            "the corpus has {} repositories, at least 15 are needed",
            entries.len()
        ));
    }
    let mixed = entries.iter().filter(|e| is_mixed(&e.manifest)).count();
    if mixed < 3 {
        out.push(format!(
            "{mixed} repositories mix TypeScript or JavaScript and Rust, at least 3 are needed"
        ));
    }
    let several = entries
        .iter()
        .filter(|e| e.manifest.several_projects)
        .count();
    if several < 3 {
        out.push(format!(
            "{several} repositories have several projects with dependencies, at least 3 are needed"
        ));
    }
    let script = entries
        .iter()
        .filter(|e| {
            e.manifest
                .ecosystems
                .iter()
                .any(|x| x == "npm" || x == "bun")
                && !e.manifest.ecosystems.iter().any(|x| x == "cargo")
        })
        .count();
    if script == 0 {
        out.push("no repository is TypeScript or JavaScript alone".to_owned());
    }
    let rust = entries
        .iter()
        .filter(|e| e.manifest.ecosystems == ["cargo"])
        .count();
    if rust == 0 {
        out.push("no repository is Rust alone".to_owned());
    }
    out
}

/// The repositories of a corpus directory: every subdirectory that holds a `corpus.toml`,
/// sorted by name.
pub(crate) fn list(corpus: &Path) -> Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(corpus)
        .map_err(|error| format!("{}: cannot be read: {error}", corpus.display()))?
    {
        let path = entry?.path();
        if path.join("corpus.toml").is_file() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}
