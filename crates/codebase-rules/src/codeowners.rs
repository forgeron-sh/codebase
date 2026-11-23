//! `codeowners.covers`: every selected project has an owner that GitHub would accept.
//!
//! GitHub reads `.github/CODEOWNERS`, then `CODEOWNERS`, then `docs/CODEOWNERS`, and the last
//! line that matches a path wins. A line with a pattern and no owner leaves the path unowned.
//! An owner is `@user`, `@org/team` or an email address. Patterns follow the gitignore rules
//! that GitHub documents: one with a slash in the beginning or the middle is anchored at the
//! root, otherwise it matches a name at any depth; `*` stays inside a segment, `**` crosses
//! them; a project is covered when the pattern matches it or a directory above it.

use codebase_model::{Finding, Project, glob_matches};

use crate::Failure;
use crate::codes;
use crate::index::Ctx;
use crate::meta::{Meta, Place};

const LOCATIONS: &[&str] = &[".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];

struct Entry {
    pattern: String,
    owners: Vec<String>,
    line: u32,
}

/// `@user`, `@org/team` or `name@host.tld`.
fn valid_owner(owner: &str) -> bool {
    let name = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if let Some(handle) = owner.strip_prefix('@') {
        return match handle.split_once('/') {
            Some((org, team)) => name(org) && name(team),
            None => name(handle),
        };
    }
    owner.split_once('@').is_some_and(|(user, host)| {
        !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
    }) && !owner.contains(char::is_whitespace)
}

fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = raw.split(" #").next().unwrap_or(raw).trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut fields = line.split_whitespace();
            let pattern = fields.next()?.to_owned();
            Some(Entry {
                pattern,
                owners: fields.map(str::to_owned).collect(),
                line: u32::try_from(index + 1).ok()?,
            })
        })
        .collect()
}

/// Whether `pattern` covers the project directory `id`.
fn covers(pattern: &str, id: &str) -> bool {
    let anchored = pattern.starts_with('/') || pattern.trim_end_matches('/').contains('/');
    let pattern = pattern.trim_start_matches('/').trim_end_matches('/');
    if id == "." {
        return matches!(pattern, "" | "*" | "**");
    }
    let mut prefix = String::new();
    for segment in id.split('/') {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(segment);
        let hit = if anchored {
            glob_matches(pattern, &prefix)
        } else {
            glob_matches(pattern, segment)
        };
        if hit {
            return true;
        }
    }
    false
}

pub(crate) fn run(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    file: Option<&str>,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    if projects.is_empty() {
        return Ok(());
    }
    let located = match file {
        Some(file) => ctx.files.contains(file).then(|| file.to_owned()),
        None => LOCATIONS
            .iter()
            .find(|path| ctx.files.contains(path))
            .map(|path| (*path).to_owned()),
    };
    let Some(path) = located else {
        let wanted = file.unwrap_or(LOCATIONS.first().copied().unwrap_or("CODEOWNERS"));
        out.push(meta.finding(
            codes::CODEOWNERS,
            format!("the repository has no CODEOWNERS file, `{wanted}` was expected"),
            "every project has an owner that GitHub knows",
            format!("create `{wanted}` with a line such as `* @your-org/your-team`"),
            Place::file(None, wanted, None),
        ));
        return Ok(());
    };
    let Some(text) = ctx.read(&path)? else {
        return Ok(());
    };
    let entries = parse(&text);
    for entry in &entries {
        for owner in entry.owners.iter().filter(|o| !valid_owner(o)) {
            out.push(meta.finding(
                codes::CODEOWNERS,
                format!("`{owner}` is not an owner GitHub accepts"),
                "an owner is `@user`, `@org/team` or an email address",
                format!("write `{owner}` as `@user`, `@org/team` or an email address in `{path}`"),
                Place::file(None, &path, Some(entry.line)),
            ));
        }
    }
    for project in projects {
        let last = entries
            .iter()
            .rev()
            .find(|e| covers(&e.pattern, &project.id));
        match last {
            Some(entry) if entry.owners.iter().any(|o| valid_owner(o)) => {}
            Some(entry) => out.push(meta.finding(
                codes::CODEOWNERS,
                format!(
                    "`{}` is matched by `{}` in `{path}`, which has no valid owner",
                    project.id, entry.pattern
                ),
                "every project has an owner that GitHub knows",
                format!(
                    "add an owner after `{}` in `{path}` line {}",
                    entry.pattern, entry.line
                ),
                Place::file(Some(&project.id), &path, Some(entry.line)),
            )),
            None => out.push(meta.finding(
                codes::CODEOWNERS,
                format!("no line of `{path}` covers `{}`", project.id),
                "every project has an owner that GitHub knows",
                format!(
                    "add the line `/{}/ @your-org/your-team` to `{path}`",
                    project.id
                ),
                Place::file(Some(&project.id), &path, None),
            )),
        }
    }
    Ok(())
}
