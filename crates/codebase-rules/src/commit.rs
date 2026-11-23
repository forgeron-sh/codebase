//! `commit-msg`: Conventional Commits 1.0 (conventionalcommits.org), as a pure function of
//! the message and of the projects of the repository.
//!
//! ```text
//! <type>[(<scope>)][!]: <description>
//!
//! [body]
//!
//! [footers]
//! ```
//!
//! Lines starting with `#` are the comments git adds to the message and are ignored. Messages
//! git writes itself (`Merge ...`, `Revert "..."`, `fixup! ...`, `squash! ...`) pass.

use codebase_model::contract::{CommitMsg, OneOrMany};

/// The types of Conventional Commits and of the Angular convention.
const DEFAULT_TYPES: &[&str] = &[
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

/// The longest first line when the rule does not say.
const DEFAULT_SUBJECT_MAX: usize = 100;

/// Which scopes are allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scopes {
    /// Any scope.
    Any,
    /// The path of a project, or its last segment, and these.
    Only { projects: bool, extra: Vec<String> },
}

/// The settings of the rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommitConfig {
    pub(crate) types: Vec<String>,
    pub(crate) scopes: Scopes,
    pub(crate) subject_max: usize,
}

impl CommitConfig {
    pub(crate) fn new(config: Option<&CommitMsg>) -> Self {
        let types = match config {
            Some(config) if !config.types.is_empty() => config.types.clone(),
            Some(_) | None => DEFAULT_TYPES.iter().map(|t| (*t).to_owned()).collect(),
        };
        let scopes = match config.and_then(|c| c.scopes.as_ref()) {
            None => Scopes::Any,
            Some(OneOrMany::One(one)) if one == "projects" => Scopes::Only {
                projects: true,
                extra: Vec::new(),
            },
            Some(many) => {
                let listed = many.to_vec();
                Scopes::Only {
                    projects: listed.contains(&"projects"),
                    extra: listed
                        .into_iter()
                        .filter(|scope| *scope != "projects")
                        .map(str::to_owned)
                        .collect(),
                }
            }
        };
        let subject_max = config
            .and_then(|c| c.subject_max)
            .and_then(|max| usize::try_from(max).ok())
            .unwrap_or(DEFAULT_SUBJECT_MAX);
        Self {
            types,
            scopes,
            subject_max,
        }
    }
}

/// One thing wrong with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) line: u32,
    pub(crate) what: String,
    pub(crate) fix: String,
}

fn problem(line: u32, what: impl Into<String>, fix: impl Into<String>) -> Problem {
    Problem {
        line,
        what: what.into(),
        fix: fix.into(),
    }
}

fn generated(header: &str) -> bool {
    header.starts_with("Merge ")
        || header.starts_with("Revert \"")
        || header.starts_with("fixup! ")
        || header.starts_with("squash! ")
        || header.starts_with("amend! ")
}

/// What is wrong with `message`, if anything. At most one problem per line.
pub(crate) fn check(message: &str, config: &CommitConfig, project_ids: &[&str]) -> Vec<Problem> {
    let lines: Vec<&str> = message
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let mut start = 0;
    while lines.get(start).is_some_and(|line| line.trim().is_empty()) {
        start += 1;
    }
    let Some(header) = lines.get(start).copied() else {
        return vec![problem(
            1,
            "the commit message is empty",
            "write a first line such as `feat(scope): what changed`",
        )];
    };
    if start > 0 {
        return vec![problem(
            1,
            "the commit message starts with a blank line",
            "delete the blank lines before the first line",
        )];
    }
    if generated(header) {
        return Vec::new();
    }
    let mut problems = Vec::new();
    if let Some(found) = check_header(header, config, project_ids) {
        problems.push(found);
    }
    if lines.get(1).is_some_and(|second| !second.trim().is_empty()) {
        problems.push(problem(
            2,
            "the second line of the message is not blank",
            "add an empty line between the first line and the body",
        ));
    }
    problems
}

fn check_header(header: &str, config: &CommitConfig, project_ids: &[&str]) -> Option<Problem> {
    let shape = "`<type>(<scope>): <description>`";
    let Some((head, rest)) = header.split_once(':') else {
        return Some(problem(
            1,
            format!("`{header}` is not a Conventional Commit: no `: ` after the type"),
            format!("start the message with {shape}, for example `fix: handle an empty list`"),
        ));
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, scope)) => match scope.strip_suffix(')') {
            Some(scope) => (kind, Some(scope)),
            None => {
                return Some(problem(
                    1,
                    format!("the scope of `{header}` is not closed with `)`"),
                    format!("write the first line as {shape}"),
                ));
            }
        },
        None => (head, None),
    };
    if kind.is_empty() || kind.contains(char::is_whitespace) {
        return Some(problem(
            1,
            format!("`{header}` has no type before the colon"),
            format!(
                "start the message with a type, one of {}",
                types_list(&config.types)
            ),
        ));
    }
    if !config.types.iter().any(|t| t == kind) {
        return Some(problem(
            1,
            format!("the type `{kind}` is not allowed"),
            format!("use one of {}", types_list(&config.types)),
        ));
    }
    if let Some(scope) = scope {
        if scope.is_empty() {
            return Some(problem(
                1,
                "the scope between the parentheses is empty",
                "name the scope, or delete the parentheses",
            ));
        }
        if let Scopes::Only { projects, extra } = &config.scopes {
            let allowed = extra.iter().any(|s| s == scope)
                || (*projects
                    && project_ids
                        .iter()
                        .any(|id| *id == scope || id.rsplit('/').next() == Some(scope)));
            if !allowed {
                return Some(problem(
                    1,
                    format!("the scope `{scope}` is not a project of this repository"),
                    scope_fix(config, project_ids),
                ));
            }
        }
    }
    if !rest.starts_with(' ') || rest.trim().is_empty() {
        return Some(problem(
            1,
            format!("`{header}` has no description after `{kind}: `"),
            "write a space, then a short description, after the colon",
        ));
    }
    let length = header.chars().count();
    if length > config.subject_max {
        return Some(problem(
            1,
            format!(
                "the first line has {length} characters, the limit is {}",
                config.subject_max
            ),
            format!(
                "shorten the first line to {} characters; put details in the body",
                config.subject_max
            ),
        ));
    }
    None
}

fn types_list(types: &[String]) -> String {
    types
        .iter()
        .map(|t| format!("`{t}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn scope_fix(config: &CommitConfig, project_ids: &[&str]) -> String {
    let mut names: Vec<String> = Vec::new();
    if let Scopes::Only { projects, extra } = &config.scopes {
        if *projects {
            names.extend(
                project_ids
                    .iter()
                    .map(|id| id.rsplit('/').next().unwrap_or(id).to_owned()),
            );
        }
        names.extend(extra.iter().cloned());
    }
    names.sort();
    names.dedup();
    names.truncate(8);
    if names.is_empty() {
        "delete the scope, or define the projects of the repository in codebase.toml".to_owned()
    } else {
        format!(
            "use a project as the scope, for example {}, or delete the scope",
            names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}
