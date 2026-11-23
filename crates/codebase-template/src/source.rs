//! Where a layer comes from, and what pins it (design/04 section 6, DEC-0015).
//!
//! Sources: `path:<dir>` (tests, local development), `gh:<owner>/<repo>[//<subdir>][@<ref>]`
//! and `git:<url>[//<subdir>][@<ref>]`. A reference is a tag or a branch name without `/`
//! and `:`. The lock records the commit and the tree hash of the directory; the tree hash
//! decides whether a tag moved.

use std::fmt;

use crate::error::{Result, TemplateError, codes};

/// A parsed layer source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerSource {
    /// A directory on this machine.
    Path(String),
    /// A directory of a git repository.
    Git {
        /// `gh:` form: `repo` is `owner/name` on GitHub.
        gh: bool,
        /// The repository: a URL or a path, or `owner/name` for `gh:`.
        repo: String,
        subdir: Option<String>,
        reference: Option<String>,
    },
}

fn invalid(text: &str, why: &str) -> TemplateError {
    TemplateError::new(
        codes::SOURCE,
        format!("`{text}` is not a layer source: {why}"),
        "a layer is a directory on this machine or in a git repository",
        "write `path:<dir>`, `gh:<owner>/<repo>[//<subdir>]@<tag>` or `git:<url>[//<subdir>]@<tag>`",
    )
}

/// Splits `@ref` off the end: the text after the last `@`, when it can be a reference.
fn split_reference(text: &str) -> (&str, Option<&str>) {
    if let Some(at) = text.rfind('@') {
        let (head, tail) = text.split_at(at);
        let candidate = tail.get(1..).unwrap_or("");
        let plausible = !candidate.is_empty()
            && !candidate.contains('/')
            && !candidate.contains(':')
            && (head.contains('/') || head.contains(':'));
        if plausible {
            return (head, Some(candidate));
        }
    }
    (text, None)
}

/// Splits `//subdir` off: the first `//` that is not part of a URL scheme (`://`, `:///`).
fn split_subdir(text: &str) -> (&str, Option<&str>) {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(found) = text.get(from..).and_then(|rest| rest.find("//")) {
        let index = from + found;
        let after_colon = index > 0 && bytes.get(index - 1) == Some(&b':');
        let after_slash = index > 0 && bytes.get(index - 1) == Some(&b'/');
        if !after_colon && !after_slash {
            let (head, tail) = text.split_at(index);
            return (head, tail.get(2..));
        }
        from = index + 1;
    }
    (text, None)
}

impl LayerSource {
    /// Parses a source.
    ///
    /// # Errors
    ///
    /// The text is not one of the three forms (`CBK-0407`).
    pub fn parse(text: &str) -> Result<Self> {
        if let Some(path) = text.strip_prefix("path:") {
            if path.is_empty() {
                return Err(invalid(text, "the directory is missing"));
            }
            return Ok(Self::Path(path.to_owned()));
        }
        let (gh, rest) = if let Some(rest) = text.strip_prefix("gh:") {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix("git:") {
            (false, rest)
        } else {
            return Err(invalid(
                text,
                "it starts with neither `path:`, `gh:` nor `git:`",
            ));
        };
        let (rest, reference) = split_reference(rest);
        let (repo, subdir) = split_subdir(rest);
        if repo.is_empty() {
            return Err(invalid(text, "the repository is missing"));
        }
        if gh {
            let mut parts = repo.split('/');
            let valid = matches!(
                (parts.next(), parts.next(), parts.next()),
                (Some(owner), Some(name), None) if !owner.is_empty() && !name.is_empty()
            );
            if !valid {
                return Err(invalid(text, "a GitHub repository is `<owner>/<repo>`"));
            }
        }
        if subdir.is_some_and(str::is_empty) {
            return Err(invalid(text, "the directory after `//` is empty"));
        }
        Ok(Self::Git {
            gh,
            repo: repo.to_owned(),
            subdir: subdir.map(str::to_owned),
            reference: reference.map(str::to_owned),
        })
    }

    /// The URL (or path) `git` fetches from; `None` for a local directory.
    #[must_use]
    pub fn url(&self) -> Option<String> {
        match self {
            Self::Path(_) => None,
            Self::Git { gh: true, repo, .. } => Some(format!("https://github.com/{repo}.git")),
            Self::Git {
                gh: false, repo, ..
            } => Some(repo.clone()),
        }
    }

    #[must_use]
    pub fn subdir(&self) -> Option<&str> {
        match self {
            Self::Path(_) => None,
            Self::Git { subdir, .. } => subdir.as_deref(),
        }
    }

    #[must_use]
    pub fn reference(&self) -> Option<&str> {
        match self {
            Self::Path(_) => None,
            Self::Git { reference, .. } => reference.as_deref(),
        }
    }

    /// The directory of a `path:` source.
    #[must_use]
    pub fn local_path(&self) -> Option<&str> {
        match self {
            Self::Path(path) => Some(path),
            Self::Git { .. } => None,
        }
    }

    /// The source of a directory inside this one: how a policy source gives its layers.
    #[must_use]
    pub fn join(&self, subdir: &str) -> Self {
        match self {
            Self::Path(path) => {
                Self::Path(format!("{}/{subdir}", path.trim_end_matches(['/', '\\'])))
            }
            Self::Git {
                gh,
                repo,
                subdir: base,
                reference,
            } => Self::Git {
                gh: *gh,
                repo: repo.clone(),
                subdir: Some(match base {
                    Some(base) => format!("{}/{subdir}", base.trim_end_matches('/')),
                    None => subdir.to_owned(),
                }),
                reference: reference.clone(),
            },
        }
    }
}

impl fmt::Display for LayerSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(path) => write!(f, "path:{path}"),
            Self::Git {
                gh,
                repo,
                subdir,
                reference,
            } => {
                write!(f, "{}:{repo}", if *gh { "gh" } else { "git" })?;
                if let Some(subdir) = subdir {
                    write!(f, "//{subdir}")?;
                }
                if let Some(reference) = reference {
                    write!(f, "@{reference}")?;
                }
                Ok(())
            }
        }
    }
}

/// What a layer is, as just resolved: the tag it was asked at, the commit that is, and the
/// hash of its tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub tag: Option<String>,
    pub commit: Option<String>,
    pub tree: String,
}

/// What comparing a layer with its lock found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The tree is the one that was locked.
    Unchanged,
    /// The tree changed and the change was accepted.
    Moved,
}

/// Compares a layer, as resolved now, with what the lock recorded.
///
/// The tree hash decides: a tag that moved to a commit with the same tree is not a problem.
///
/// # Errors
///
/// The tree changed and `accept_moved_tag` is not set (`CBK-0406`).
pub fn verify_pin(
    locked: &crate::lock::LockedLayer,
    now: &Pin,
    accept_moved_tag: bool,
) -> Result<Verdict> {
    if locked.tree == now.tree {
        return Ok(Verdict::Unchanged);
    }
    if accept_moved_tag {
        return Ok(Verdict::Moved);
    }
    let what = match &locked.tag {
        Some(tag) => format!(
            "the tag `{tag}` of layer `{}` no longer points at the content that was locked",
            locked.name
        ),
        None => format!("layer `{}` changed since it was locked", locked.name),
    };
    Err(TemplateError::new(
        codes::MOVED_TAG,
        what,
        "codebase.lock pins each layer by the hash of its tree (DEC-0015); a changed tree is refused so that a tag cannot change a repository silently",
        "if the change is expected, run the command again with `--accept-moved-tag`; otherwise restore the layer",
    ))
}
