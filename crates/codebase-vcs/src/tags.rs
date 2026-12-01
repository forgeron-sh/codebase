//! The tags of a git repository, read with `git ls-remote --tags` (DEC-0046). It works the
//! same on a URL and on a local path, so the tests need no network. The latest version of a
//! layer is chosen from these names by `codebase-update`, the latest version of a tool whose
//! versions come from `git-tags` by `codebase-store` (MIS-0031).

use std::collections::BTreeMap;
use std::process::Stdio;

use crate::fetch::run_bytes;
use crate::{GitError, GitErrorKind};

/// A tag and the commit it points at (the peeled one for an annotated tag).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub commit: String,
}

/// The tags of the repository at `url`, sorted by name.
///
/// # Errors
///
/// `git` is missing, or the repository cannot be reached (`GitErrorKind::Failed`).
pub fn list_tags(url: &str) -> Result<Vec<Tag>, GitError> {
    if url.starts_with('-') || url.is_empty() {
        return Err(GitError {
            kind: GitErrorKind::Failed,
            message: format!("`{url}` is not a repository"),
        });
    }
    let output =
        run_bytes(&["ls-remote", "--tags", "--", url], Stdio::null()).map_err(|error| {
            GitError {
                kind: error.kind,
                message: format!("cannot list the tags of `{url}`: {}", error.message),
            }
        })?;
    Ok(parse_tags(&String::from_utf8_lossy(&output)))
}

/// The names of the tags of the repository at `url`, as `git ls-remote --tags --refs` lists
/// them (sorted by name), each once: a peeled `^{}` line is not a name. It runs `git` as
/// [`list_tags`] does, with the same environment (no prompt for credentials, no optional lock)
/// and no timeout of its own. The caller decides which URLs it may be given.
///
/// # Errors
///
/// `git` is missing (`GitErrorKind::NotInstalled`), `url` starts with `-` or is empty, or the
/// repository cannot be reached (`GitErrorKind::Failed`).
pub fn list_tag_names(url: &str) -> Result<Vec<String>, GitError> {
    if url.starts_with('-') || url.is_empty() {
        return Err(GitError {
            kind: GitErrorKind::Failed,
            message: format!("`{url}` is not a repository"),
        });
    }
    let output = run_bytes(&names_arguments(url), Stdio::null()).map_err(|error| GitError {
        kind: error.kind,
        message: format!("cannot list the tags of `{url}`: {}", error.message),
    })?;
    Ok(parse_names(&String::from_utf8_lossy(&output)))
}

/// The arguments of `git` for [`list_tag_names`].
fn names_arguments(url: &str) -> Vec<&str> {
    vec!["ls-remote", "--tags", "--refs", "--", url]
}

/// The names of `<oid>\trefs/tags/<name>` lines, in their order; a line of another reference, a
/// peeled `<name>^{}` line and a line without a tab are not names.
fn parse_names(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(_, reference)| reference.strip_prefix("refs/tags/"))
        .filter(|name| !name.ends_with("^{}") && !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `<oid>\trefs/tags/<name>` lines; an annotated tag has a second line `<name>^{}` with the
/// commit, which wins over the line of the tag object.
fn parse_tags(listing: &str) -> Vec<Tag> {
    let mut tags: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for line in listing.lines() {
        let Some((oid, reference)) = line.split_once('\t') else {
            continue;
        };
        let Some(name) = reference.strip_prefix("refs/tags/") else {
            continue;
        };
        let (name, peeled) = match name.strip_suffix("^{}") {
            Some(name) => (name, true),
            None => (name, false),
        };
        match tags.get(name) {
            Some((_, true)) if !peeled => {}
            _ => {
                tags.insert(name.to_owned(), (oid.to_owned(), peeled));
            }
        }
    }
    tags.into_iter()
        .map(|(name, (commit, _))| Tag { name, commit })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{names_arguments, parse_names, parse_tags};

    /// MIS-0034 H1 (NB-0048): the listing of the names is bounded by git's own low-speed
    /// limit, given before `ls-remote` (a `-c` is an option of `git`, not of the command).
    #[test]
    fn the_listing_of_names_is_bounded_by_a_low_speed_limit() {
        assert_eq!(
            names_arguments("https://git.acme.example/acme.git"),
            [
                "-c",
                "http.lowSpeedLimit=1",
                "-c",
                "http.lowSpeedTime=60",
                "ls-remote",
                "--tags",
                "--refs",
                "--",
                "https://git.acme.example/acme.git",
            ]
        );
    }

    #[test]
    fn names_are_read_from_the_tag_lines_and_peeled_lines_are_not_names() {
        let listing = "aaa\trefs/tags/v1\nbbb\trefs/tags/v1^{}\nccc\trefs/tags/bun-v2\nddd\trefs/heads/x\nno tab\n";
        assert_eq!(parse_names(listing), ["v1", "bun-v2"]);
        assert_eq!(parse_names("bbb\trefs/tags/v1^{}\n"), Vec::<String>::new());
        assert_eq!(parse_names(""), Vec::<String>::new());
    }

    #[test]
    fn peeled_tags_win_whatever_the_order() {
        let listing =
            "aaa\trefs/tags/v1\nbbb\trefs/tags/v1^{}\nccc\trefs/tags/v2\nddd\trefs/heads/x\n";
        let tags = parse_tags(listing);
        let pairs: Vec<(&str, &str)> = tags
            .iter()
            .map(|t| (t.name.as_str(), t.commit.as_str()))
            .collect();
        assert_eq!(pairs, [("v1", "bbb"), ("v2", "ccc")]);
        let reversed = parse_tags("bbb\trefs/tags/v1^{}\naaa\trefs/tags/v1\n");
        assert_eq!(reversed.first().map(|t| t.commit.as_str()), Some("bbb"));
    }
}
