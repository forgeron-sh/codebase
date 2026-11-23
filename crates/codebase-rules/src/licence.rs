//! `licence` per path: the outbound licence of each project is the one the contract declares
//! (design/02 section 3.5): the SPDX field of its manifest says it, and the text of the licence
//! sits where it must.
//!
//! The licence a project must have is, in order: `[project."x"] licence`, the
//! `[[licences.override]]` whose `paths` match it, the `licence` of its kind, then
//! `[licences] default`.

use codebase_model::contract::{Contract, Severity};
use codebase_model::{Finding, Project, glob_matches, line_at};
use serde_json::Value;
use toml::de::{DeTable, DeValue};

use crate::Failure;
use crate::codes;
use crate::index::{Ctx, matching, resolve};
use crate::meta::{Meta, Place};

/// The licence the contract wants for a project, if it says.
fn expected<'a>(contract: &'a Contract, project: &Project) -> Option<&'a str> {
    let by_key = contract
        .project
        .iter()
        .filter(|(key, _)| {
            glob_matches(key, &project.id) || project.aliases.iter().any(|a| a == *key)
        })
        .find_map(|(_, extra)| extra.licence.as_deref());
    let by_override = || {
        contract
            .licences
            .iter()
            .flat_map(|l| l.r#override.iter())
            .find(|o| o.paths.iter().any(|glob| glob_matches(glob, &project.id)))
            .map(|o| o.licence.as_str())
    };
    let by_kind = || {
        project
            .kind
            .as_ref()
            .and_then(|kind| contract.kinds.get(kind))
            .and_then(|kind| kind.licence.as_deref())
    };
    let by_default = || {
        contract
            .licences
            .as_ref()
            .and_then(|l| l.default.as_deref())
    };
    by_key
        .or_else(by_override)
        .or_else(by_kind)
        .or_else(by_default)
}

/// The licence a manifest declares: the value, and its line.
struct Declared {
    value: Option<String>,
    line: Option<u32>,
}

pub(crate) fn run(
    ctx: &Ctx<'_>,
    projects: &[&Project],
    policy: Option<Severity>,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    let contract = ctx.input.contract;
    let meta = Meta::built_in("licence", policy, ctx.input.now);
    if let Some(licences) = &contract.licences
        && let (Some(file), Some(default)) = (&licences.file, &licences.default)
        && !ctx.files.exists(file)
    {
        out.push(meta.finding(
            codes::LICENCE,
            format!("the licence text `{file}` is missing at the root of the repository"),
            "the repository publishes under its default licence and carries its text",
            format!("add `{file}` with the text of `{default}` at the root"),
            Place::file(None, file, None),
        ));
    }
    for project in projects {
        let Some(licence) = expected(contract, project) else {
            continue;
        };
        for manifest in &project.manifests {
            let Some(text) = ctx.read(&manifest.path)? else {
                continue;
            };
            let declared = match manifest.ecosystem.as_str() {
                "npm" => npm_licence(&text),
                "cargo" => cargo_licence(ctx, &manifest.path, &text)?,
                _ => None,
            };
            let Some(declared) = declared else { continue };
            let how = if manifest.ecosystem == "cargo" {
                format!(
                    "set `license = \"{licence}\"` in `[package]` of `{}`",
                    manifest.path
                )
            } else {
                format!("set `\"license\": \"{licence}\"` in `{}`", manifest.path)
            };
            let message = match declared.value.as_deref() {
                Some(value) if value.trim() == licence => continue,
                Some(value) => format!(
                    "`{}` declares the licence `{value}` in `{}`, expected `{licence}`",
                    project.id, manifest.path
                ),
                None => format!(
                    "`{}` declares no licence in `{}`, expected `{licence}`",
                    project.id, manifest.path
                ),
            };
            out.push(meta.finding(
                codes::LICENCE,
                message,
                "the outbound licence of a project is the one the contract declares",
                how,
                Place::file(Some(&project.id), &manifest.path, declared.line),
            ));
        }
    }
    for over in contract.licences.iter().flat_map(|l| l.r#override.iter()) {
        for project in projects {
            if !over
                .paths
                .iter()
                .any(|glob| glob_matches(glob, &project.id))
            {
                continue;
            }
            for required in over.requires.iter().filter(|r| !r.ends_with('?')) {
                let absolute = resolve(&project.id, required);
                if matching(&ctx.files, &absolute).is_empty() {
                    out.push(meta.finding(
                        codes::LICENCE,
                        format!(
                            "`{}` is licensed `{}` and has no `{required}`",
                            project.id, over.licence
                        ),
                        "each root with its own licence carries the text of that licence",
                        format!("add `{absolute}` with the text of `{}`", over.licence),
                        Place::file(Some(&project.id), &absolute, None),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `None` when the manifest is not a package.
fn npm_licence(text: &str) -> Option<Declared> {
    let root: Value = serde_json::from_str(text).ok()?;
    root.as_object()?;
    let value = match root.get("license") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(o)) => o.get("type").and_then(Value::as_str).map(str::to_owned),
        Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_)) | None => None,
    };
    let line = text.find("\"license\"").map(|at| line_at(text, at));
    Some(Declared { value, line })
}

/// `None` when the manifest has no `[package]`; `license.workspace = true` is read from the
/// workspace root.
fn cargo_licence(ctx: &Ctx<'_>, path: &str, text: &str) -> Result<Option<Declared>, Failure> {
    let Ok(root) = DeTable::parse(text) else {
        return Ok(None);
    };
    let Some(package) = entry(root.get_ref(), "package").and_then(|v| v.1.get_ref().as_table())
    else {
        return Ok(None);
    };
    if entry(package, "license-file").is_some() {
        return Ok(None);
    }
    let Some((key, value)) = entry(package, "license") else {
        return Ok(Some(Declared {
            value: None,
            line: None,
        }));
    };
    let line = Some(line_at(text, key.span().start));
    let value = match value.get_ref() {
        DeValue::String(s) => Some(s.as_ref().to_owned()),
        DeValue::Table(_) => workspace_licence(ctx, path)?,
        DeValue::Integer(_)
        | DeValue::Float(_)
        | DeValue::Boolean(_)
        | DeValue::Datetime(_)
        | DeValue::Array(_) => None,
    };
    Ok(Some(Declared { value, line }))
}

/// `[workspace.package] license` of the closest manifest above `path` that has a workspace.
fn workspace_licence(ctx: &Ctx<'_>, path: &str) -> Result<Option<String>, Failure> {
    let mut dir = path.rsplit_once('/').map_or("", |(dir, _)| dir).to_owned();
    loop {
        let candidate = if dir.is_empty() {
            "Cargo.toml".to_owned()
        } else {
            format!("{dir}/Cargo.toml")
        };
        if candidate != path
            && let Some(text) = ctx.read(&candidate)?
            && let Ok(root) = DeTable::parse(&text)
            && let Some(workspace) =
                entry(root.get_ref(), "workspace").and_then(|v| v.1.get_ref().as_table())
        {
            return Ok(entry(workspace, "package")
                .and_then(|v| v.1.get_ref().as_table())
                .and_then(|package| entry(package, "license"))
                .and_then(|v| v.1.get_ref().as_str().map(str::to_owned)));
        }
        if dir.is_empty() {
            return Ok(None);
        }
        dir = dir
            .rsplit_once('/')
            .map_or("", |(parent, _)| parent)
            .to_owned();
    }
}

type Entry<'a, 'i> = (
    &'a toml::Spanned<toml::de::DeString<'i>>,
    &'a toml::Spanned<DeValue<'i>>,
);

fn entry<'a, 'i>(table: &'a DeTable<'i>, name: &str) -> Option<Entry<'a, 'i>> {
    table.iter().find(|(key, _)| key.get_ref().as_ref() == name)
}
