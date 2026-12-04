//! The output trees of the tasks of a run (MIS-0057 C2): what each task's `outputs` cover once
//! the run has ended, read by the harness itself, with its own matcher, never with Codebase's.
//!
//! An `outputs` pattern is read as `docs/cache.md` ("Outputs") says: relative to the project's
//! directory, or to the root for a pattern that starts with `/`; `*` and `?` inside one
//! component, `**` for any number of components; a pattern covers a path when it matches the
//! path or one of its parents. The walk starts at the literal directories the pattern starts
//! with, follows no link, never enters `.git`, and enters `node_modules` only when the literal
//! start of the pattern goes through it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::Result;

/// One entry of an output tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Node {
    /// A regular file: the SHA-256 of its bytes and its executable bit.
    File { sha256: String, executable: bool },
    /// A symbolic link: its target as written.
    Link { target: String },
    /// A directory with nothing in it.
    EmptyDir,
}

impl Node {
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::File { sha256, executable } => {
                let short = sha256.get(..12).unwrap_or(sha256);
                if *executable {
                    format!("file {short}… (executable)")
                } else {
                    format!("file {short}…")
                }
            }
            Self::Link { target } => format!("link to `{target}`"),
            Self::EmptyDir => "empty directory".to_owned(),
        }
    }
}

/// Paths relative to the root of the repository, with `/`.
pub(crate) type Tree = BTreeMap<String, Node>;

/// The components of a pattern resolved against the root: `.` and empty components dropped,
/// `..` taken back. `None` when it climbs above the root.
pub(crate) fn resolve(project: &str, pattern: &str) -> Option<Vec<String>> {
    let joined = match pattern.strip_prefix('/') {
        Some(rest) => rest.to_owned(),
        None if project.is_empty() || project == "." => pattern.to_owned(),
        None => format!("{project}/{pattern}"),
    };
    let mut out: Vec<String> = Vec::new();
    for component in joined.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other => out.push(other.to_owned()),
        }
    }
    Some(out)
}

fn has_glob(component: &str) -> bool {
    component.contains(['*', '?', '[', ']', '{', '}'])
}

/// `*` (any characters) and `?` (one character) inside one component.
pub(crate) fn segment_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    fn go(pattern: &[char], text: &[char]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            Some(('*', rest)) => (0..=text.len()).any(|i| go(rest, text.get(i..).unwrap_or(&[]))),
            Some(('?', rest)) => text.split_first().is_some_and(|(_, tail)| go(rest, tail)),
            Some((c, rest)) => text
                .split_first()
                .is_some_and(|(t, tail)| t == c && go(rest, tail)),
        }
    }
    go(&pattern, &text)
}

/// Whether the components of a pattern match the components of a path exactly.
pub(crate) fn matches<S: AsRef<str>>(pattern: &[S], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first.as_ref() == "**" => {
            (0..=path.len()).any(|i| matches(rest, path.get(i..).unwrap_or(&[])))
        }
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(p, tail)| segment_matches(first.as_ref(), p) && matches(rest, tail)),
    }
}

/// Whether a pattern covers a path: it matches the path or one of its parents.
pub(crate) fn covers<S: AsRef<str>>(pattern: &[S], path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    (1..=parts.len()).any(|n| matches(pattern, parts.get(..n).unwrap_or(&[])))
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or(&[]));
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(unix)]
fn executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_metadata: &fs::Metadata) -> bool {
    false
}

/// Walks `dir` (relative path `rel`), adding to `out` what `pattern` covers. `literal` is the
/// number of literal components the pattern starts with: a `node_modules` deeper than them is
/// not entered.
fn walk(
    root: &Path,
    rel: &str,
    depth: usize,
    pattern: &[String],
    literal: usize,
    out: &mut Tree,
) -> Result<()> {
    let path = root.join(rel);
    let Ok(metadata) = fs::symlink_metadata(&path) else {
        return Ok(());
    };
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name == ".git" || (name == "node_modules" && depth > literal) {
        return Ok(());
    }
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        if covers(pattern, rel) {
            let target = fs::read_link(&path)?;
            out.insert(
                rel.to_owned(),
                Node::Link {
                    target: target.to_string_lossy().into_owned(),
                },
            );
        }
    } else if file_type.is_dir() {
        let mut children: Vec<String> = Vec::new();
        for entry in fs::read_dir(&path)? {
            children.push(entry?.file_name().to_string_lossy().into_owned());
        }
        children.sort();
        if children.is_empty() && covers(pattern, rel) {
            out.insert(rel.to_owned(), Node::EmptyDir);
        }
        for child in children {
            walk(
                root,
                &format!("{rel}/{child}"),
                depth + 1,
                pattern,
                literal,
                out,
            )?;
        }
    } else if file_type.is_file() && covers(pattern, rel) {
        out.insert(
            rel.to_owned(),
            Node::File {
                sha256: sha256_file(&path)?,
                executable: executable(&metadata),
            },
        );
    }
    Ok(())
}

/// The tree the `outputs` of a task of `project` cover in `root`.
pub(crate) fn outputs(root: &Path, project: &str, patterns: &[String]) -> Result<Tree> {
    let mut tree = Tree::new();
    for pattern in patterns {
        let Some(components) = resolve(project, pattern) else {
            continue;
        };
        let literal: Vec<&String> = components.iter().take_while(|c| !has_glob(c)).collect();
        if literal.is_empty() {
            // A pattern that starts with a wildcard: Codebase does not cache such a task
            // (`docs/cache.md`), and the harness does not walk the whole repository for it.
            continue;
        }
        let start: Vec<&str> = literal.iter().map(|c| c.as_str()).collect();
        walk(
            root,
            &start.join("/"),
            literal.len(),
            &components,
            literal.len(),
            &mut tree,
        )?;
    }
    Ok(tree)
}

/// The first path (in path order) where two trees differ, outside the excluded paths, with what
/// each side holds.
pub(crate) fn first_difference(
    left: &Tree,
    right: &Tree,
    excluded: &dyn Fn(&str) -> bool,
) -> Option<(String, String, String)> {
    let mut paths: Vec<&String> = left.keys().chain(right.keys()).collect();
    paths.sort();
    paths.dedup();
    for path in paths {
        if excluded(path) {
            continue;
        }
        let a = left.get(path);
        let b = right.get(path);
        if a != b {
            let say =
                |node: Option<&Node>| node.map_or_else(|| "nothing".to_owned(), Node::describe);
            return Some((path.clone(), say(a), say(b)));
        }
    }
    None
}

/// Every path where two trees differ.
pub(crate) fn differences(left: &Tree, right: &Tree) -> Vec<String> {
    let mut paths: Vec<&String> = left.keys().chain(right.keys()).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter(|path| left.get(*path) != right.get(*path))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_cover_paths_and_their_children() {
        let dist = resolve("packages/a", "dist/**").unwrap_or_default();
        assert!(covers(&dist, "packages/a/dist/x.js"));
        assert!(covers(&dist, "packages/a/dist"));
        assert!(!covers(&dist, "packages/b/dist/x.js"));
        let rooted = resolve("packages/a", "/out/*.txt").unwrap_or_default();
        assert!(covers(&rooted, "out/a.txt"));
        assert!(!covers(&rooted, "out/a/b.json"));
        let dir = resolve(".", "dist").unwrap_or_default();
        assert!(covers(&dir, "dist/deep/file"));
        assert!(resolve(".", "../x").is_none());
        assert!(segment_matches("*.d.ts", "index.d.ts"));
        assert!(!segment_matches("?.js", "ab.js"));
    }
}
