//! `versions.exact`: dependency requirements in native manifests are exact (design/03 section
//! 3.2, `[ecosystems.<name>] exact_versions`).
//!
//! npm: `1.2.3`, never `^1.2.3`, `~1`, `*`, `latest`; the `workspace:`, `catalog:`, `file:`,
//! `link:` and git or URL specs are not registry versions and pass. Cargo: `=1.2.3`; a
//! dependency by `path`, `git` or `workspace = true` passes. `peerDependencies` state a range
//! on purpose and are not checked.

use codebase_model::contract::{ExactVersions, Severity};
use codebase_model::{Finding, Project, line_at};
use serde_json::Value;
use toml::de::{DeTable, DeValue};

use crate::Failure;
use crate::codes;
use crate::index::Ctx;
use crate::meta::{Meta, Place};

const NPM_TABLES: &[&str] = &["dependencies", "devDependencies", "optionalDependencies"];
const CARGO_TABLES: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

/// Whether the project is an app, for `apps-only`.
fn is_app(project: &Project) -> bool {
    project.kind.as_deref() == Some("app") || project.tags.iter().any(|t| t == "app")
}

fn digits_first(text: &str) -> &str {
    text.trim_start_matches(|c: char| !c.is_ascii_digit())
}

/// An npm requirement that names one version.
fn npm_exact(req: &str) -> bool {
    let req = req.trim();
    let passes = [
        "workspace:",
        "catalog:",
        "file:",
        "link:",
        "portal:",
        "git+",
        "git:",
        "github:",
        "http://",
        "https://",
    ];
    if passes.iter().any(|prefix| req.starts_with(prefix)) {
        return true;
    }
    if let Some(alias) = req.strip_prefix("npm:") {
        return alias.rsplit_once('@').is_some_and(|(_, v)| npm_exact(v));
    }
    is_three_part(req)
}

/// `1.2.3`, with an optional pre-release and build part.
pub(crate) fn is_three_part(text: &str) -> bool {
    let core = text.split(['-', '+']).next().unwrap_or(text);
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

/// A Cargo requirement that names one version: `=1.2.3`.
fn cargo_exact(req: &str) -> bool {
    req.trim()
        .strip_prefix('=')
        .is_some_and(|v| is_three_part(v.trim()))
}

pub(crate) fn run(
    ctx: &Ctx<'_>,
    projects: &[&Project],
    policy: Option<Severity>,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    let contract = ctx.input.contract;
    let meta = Meta::built_in("versions-exact", policy, ctx.input.now);
    for (ecosystem, settings) in &contract.ecosystems {
        let mode = settings.exact_versions;
        if mode.is_none() || mode == Some(ExactVersions::None) {
            continue;
        }
        for project in projects {
            if mode == Some(ExactVersions::AppsOnly) && !is_app(project) {
                continue;
            }
            for manifest in project
                .manifests
                .iter()
                .filter(|m| &m.ecosystem == ecosystem)
            {
                let Some(text) = ctx.read(&manifest.path)? else {
                    continue;
                };
                let requirements = match ecosystem.as_str() {
                    "npm" => npm_requirements(&text),
                    "cargo" => cargo_requirements(&text),
                    _ => Vec::new(),
                };
                for found in requirements {
                    if found.exact {
                        continue;
                    }
                    let suggestion = digits_first(&found.req);
                    let (example, how) = if ecosystem == "cargo" {
                        (format!("\"={suggestion}\""), "then run `cargo update`")
                    } else {
                        (format!("\"{suggestion}\""), "then refresh the lockfile")
                    };
                    out.push(meta.finding(
                        codes::VERSIONS,
                        format!(
                            "`{}` is `{}` in `{}`, not an exact version",
                            found.name, found.req, manifest.path
                        ),
                        "requirements are pinned to one version; the lockfile alone is not enough",
                        format!(
                            "write the exact version of `{}` in `{}`, for example {example}, {how}",
                            found.name, manifest.path
                        ),
                        Place::file(Some(&project.id), &manifest.path, found.line),
                    ));
                }
            }
        }
    }
    Ok(())
}

struct Requirement {
    name: String,
    req: String,
    exact: bool,
    line: Option<u32>,
}

fn npm_requirements(text: &str) -> Vec<Requirement> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for table in NPM_TABLES {
        let Some(entries) = root.get(table).and_then(Value::as_object) else {
            continue;
        };
        let table_at = text.find(&format!("\"{table}\"")).unwrap_or(0);
        for (name, req) in entries {
            let Some(req) = req.as_str() else { continue };
            let needle = format!("\"{name}\"");
            let at = text
                .get(table_at..)
                .and_then(|rest| rest.find(&needle))
                .map(|i| table_at + i);
            found.push(Requirement {
                name: name.clone(),
                req: req.to_owned(),
                exact: npm_exact(req),
                line: at.map(|at| line_at(text, at)),
            });
        }
    }
    found
}

fn cargo_requirements(text: &str) -> Vec<Requirement> {
    let Ok(root) = DeTable::parse(text) else {
        return Vec::new();
    };
    let root = root.get_ref();
    let mut found = Vec::new();
    let mut visit = |table: &DeTable<'_>| {
        for (key, value) in table.iter() {
            let name = key.get_ref().as_ref();
            let line = Some(line_at(text, key.span().start));
            let req = match value.get_ref() {
                DeValue::String(version) => Some(version.as_ref().to_owned()),
                DeValue::Table(spec) => {
                    let workspace = get(spec, "workspace")
                        .and_then(|v| v.get_ref().as_bool())
                        .unwrap_or(false);
                    if workspace {
                        None
                    } else {
                        get(spec, "version")
                            .and_then(|v| v.get_ref().as_str())
                            .map(str::to_owned)
                    }
                }
                DeValue::Integer(_)
                | DeValue::Float(_)
                | DeValue::Boolean(_)
                | DeValue::Datetime(_)
                | DeValue::Array(_) => None,
            };
            if let Some(req) = req {
                found.push(Requirement {
                    name: name.to_owned(),
                    exact: cargo_exact(&req),
                    req,
                    line,
                });
            }
        }
    };
    for name in CARGO_TABLES {
        if let Some(table) = get(root, name).and_then(|v| v.get_ref().as_table()) {
            visit(table);
        }
    }
    if let Some(workspace) = get(root, "workspace").and_then(|v| v.get_ref().as_table())
        && let Some(table) = get(workspace, "dependencies").and_then(|v| v.get_ref().as_table())
    {
        visit(table);
    }
    if let Some(targets) = get(root, "target").and_then(|v| v.get_ref().as_table()) {
        for (_, target) in targets.iter() {
            let Some(target) = target.get_ref().as_table() else {
                continue;
            };
            for name in CARGO_TABLES {
                if let Some(table) = get(target, name).and_then(|v| v.get_ref().as_table()) {
                    visit(table);
                }
            }
        }
    }
    found.sort_by_key(|r| r.line);
    found
}

fn get<'a, 'i>(table: &'a DeTable<'i>, name: &str) -> Option<&'a toml::Spanned<DeValue<'i>>> {
    table
        .iter()
        .find(|(key, _)| key.get_ref().as_ref() == name)
        .map(|(_, value)| value)
}
