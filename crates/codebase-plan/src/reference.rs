//! `needs` entries and targets: `name`, `project#name`, `selector#name`, `^name`.

use std::collections::HashMap;

use codebase_model::Project;
use codebase_rules::Selector;

/// A reference as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parsed<'t> {
    /// `name`: a task of the same project (a `needs` entry), or of every project (a target).
    Bare(&'t str),
    /// `^name`: the task of each direct dependency project.
    Up(&'t str),
    /// `project#name` or `selector#name`.
    Qualified(&'t str, &'t str),
}

/// Whether `name` can name a task: not empty, no `#`, not starting with `^`.
fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('#') && !name.starts_with('^')
}

/// Reads a reference.
///
/// # Errors
///
/// Why it cannot be read.
pub(crate) fn parse(text: &str) -> Result<Parsed<'_>, &'static str> {
    if let Some(name) = text.strip_prefix('^') {
        return if is_name(name) {
            Ok(Parsed::Up(name))
        } else {
            Err("`^` is followed by the name of a task, as in `^build`")
        };
    }
    match text.split_once('#') {
        Some((left, name)) => {
            if left.is_empty() || !is_name(name) {
                Err("a qualified reference is `project#name` or `selector#name`, both sides set")
            } else {
                Ok(Parsed::Qualified(left, name))
            }
        }
        None if is_name(text) => Ok(Parsed::Bare(text)),
        None => Err("a reference is `name`, `project#name`, `selector#name` or `^name`"),
    }
}

/// What the left side of `left#name` designates.
pub(crate) enum Selected {
    /// A project, by its id or one of its aliases.
    Project(String),
    /// The projects a selector matches, sorted; never empty.
    Projects(Vec<String>),
    /// A plain path that is no project.
    UnknownProject,
    /// A selector that matches no project.
    Nothing,
    /// Not a selector: why.
    Invalid(String),
}

/// Whether the text is a plain path, as a project id is, and not a selector.
pub(crate) fn is_plain_path(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_whitespace() || ":*?()&|![]{}".contains(c))
}

/// The id of every project by its id and by each of its aliases.
pub(crate) fn names(projects: &[Project]) -> HashMap<&str, &str> {
    let mut out = HashMap::new();
    for project in projects {
        for alias in &project.aliases {
            out.entry(alias.as_str()).or_insert(project.id.as_str());
        }
    }
    // An id wins over an alias that is spelled the same.
    for project in projects {
        out.insert(project.id.as_str(), project.id.as_str());
    }
    out
}

/// `names` is [`names`] of `projects`.
pub(crate) fn select(left: &str, projects: &[Project], names: &HashMap<&str, &str>) -> Selected {
    if let Some(id) = names.get(left) {
        return Selected::Project((*id).to_owned());
    }
    if is_plain_path(left) {
        return Selected::UnknownProject;
    }
    match Selector::parse(left) {
        Err(error) => Selected::Invalid(error.to_string()),
        Ok(selector) => {
            let ids: Vec<String> = projects
                .iter()
                .filter(|p| selector.matches(p))
                .map(|p| p.id.clone())
                .collect();
            if ids.is_empty() {
                Selected::Nothing
            } else {
                Selected::Projects(ids)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Parsed, parse};

    #[test]
    fn references() {
        assert_eq!(parse("build"), Ok(Parsed::Bare("build")));
        assert_eq!(parse("^build"), Ok(Parsed::Up("build")));
        assert_eq!(
            parse("packages/a#build"),
            Ok(Parsed::Qualified("packages/a", "build"))
        );
        assert_eq!(
            parse("tag:x & !kind:app#build"),
            Ok(Parsed::Qualified("tag:x & !kind:app", "build"))
        );
        assert!(parse("").is_err());
        assert!(parse("^").is_err());
        assert!(parse("^a#b").is_err());
        assert!(parse("#build").is_err());
        assert!(parse("a#").is_err());
        assert!(parse("a#b#c").is_err());
    }
}
