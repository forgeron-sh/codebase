//! `require_mention`, `file_contains`, `file_matches`: what files say.

use codebase_model::{Finding, Project};
use regex::Regex;

use crate::Failure;
use crate::codes;
use crate::config::Of;
use crate::index::{Ctx, resolve};
use crate::meta::{Meta, Place};

/// A file of the repository mentions each project.
pub(crate) fn mention(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    file: &str,
    of: Of,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    let text = ctx.read(file)?;
    for project in projects {
        let needle = match of {
            Of::Path => project.id.as_str(),
            Of::Name => project.id.rsplit('/').next().unwrap_or(&project.id),
        };
        let found = text.as_ref().is_some_and(|text| mentions(text, needle));
        if found {
            continue;
        }
        let message = if text.is_some() {
            format!("`{file}` does not mention `{needle}`")
        } else {
            format!("`{file}` does not exist, so it does not mention `{needle}`")
        };
        out.push(meta.finding(
            codes::MENTION,
            message,
            "every project is listed in this file",
            format!("add a line for `{needle}` to `{file}`"),
            Place::file(Some(&project.id), file, None),
        ));
    }
    Ok(())
}

/// Whether `text` contains `needle` as a whole path: not inside a longer name (`packages/ab`
/// does not mention `packages/a`), but `./packages/a/` and `` `packages/a` `` do.
pub(crate) fn mentions(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    text.match_indices(needle).any(|(start, found)| {
        let before = text.get(..start).unwrap_or("");
        let after = text.get(start + found.len()..).unwrap_or("");
        let continues = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        let before_ok = match before.chars().last() {
            None => true,
            Some('/') => before.ends_with("./"),
            Some(c) => !continues(c) && c != '.',
        };
        let after_ok = after.chars().next().is_none_or(|c| !continues(c));
        before_ok && after_ok
    })
}

/// A file of the project contains a text.
pub(crate) fn contains(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    file: &str,
    needle: &str,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    for project in projects {
        let path = resolve(&project.id, file);
        let text = ctx.read(&path)?;
        let message = match text.as_deref() {
            Some(text) if text.contains(needle) => continue,
            Some(_) => format!("`{path}` does not contain `{}`", one_line(needle)),
            None => format!(
                "`{path}` does not exist, so it does not contain `{}`",
                one_line(needle)
            ),
        };
        out.push(meta.finding(
            codes::FILE_CONTAINS,
            message,
            "this file must contain this text",
            format!("add `{}` to `{path}`", one_line(needle)),
            Place::file(Some(&project.id), &path, None),
        ));
    }
    Ok(())
}

/// A file of the project matches an expression from its first to its last character.
pub(crate) fn matches(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    file: &str,
    pattern: &Regex,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    for project in projects {
        let path = resolve(&project.id, file);
        let text = ctx.read(&path)?;
        let message = match text.as_deref() {
            Some(text) if pattern.is_match(text) => continue,
            Some(_) => format!("`{path}` does not match the pattern required of it"),
            None => {
                format!("`{path}` does not exist, so it cannot match the pattern required of it")
            }
        };
        out.push(meta.finding(
            codes::FILE_MATCHES,
            message,
            "the whole file must match this pattern",
            format!(
                "rewrite `{path}` so that it matches `{}`",
                one_line(pattern_text(pattern))
            ),
            Place::file(Some(&project.id), &path, None),
        ));
    }
    Ok(())
}

/// The expression as the author wrote it, without the anchors added around it.
fn pattern_text(pattern: &Regex) -> &str {
    let text = pattern.as_str();
    text.strip_prefix("\\A(?:")
        .and_then(|rest| rest.strip_suffix(")\\z"))
        .unwrap_or(text)
}

/// Text on one line, with the line breaks written out.
fn one_line(text: &str) -> String {
    text.replace('\n', "\\n").replace('\r', "\\r")
}
