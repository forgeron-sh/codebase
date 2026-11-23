//! From what the readers found and the contract to the workspace model: which directories
//! are projects, their kinds and tags, the edges (from manifests and declared), and the
//! notices. Pure: no file is read here.

use std::collections::{BTreeMap, BTreeSet};

use codebase_contract::{
    Classify, Contract, Diagnostic, EcosystemProjects, Severity, codes as contract_codes,
};

use crate::codes;
use crate::locate::{Locator, Step};
use crate::native::Discovered;
use crate::path::glob_matches;
use crate::types::{
    Edge, EdgeSource, ManifestRef, Member, Notice, Project, SCHEMA, Scope, Workspace,
};

/// The name of the contract in the provenance of declared edges.
pub const CONTRACT_FILE: &str = "codebase.toml";

/// What the model knows about a project before kinds are applied.
#[derive(Default)]
struct Draft {
    aliases: BTreeSet<String>,
    manifests: BTreeSet<(String, String)>,
    languages: BTreeSet<String>,
    members: BTreeSet<(String, String)>,
}

/// Builds the model.
///
/// `contract_text` is the text `contract` was parsed from; it is only used to give the
/// diagnostics and the declared edges a line.
///
/// # Errors
///
/// A path matched by two kinds (`CBK-0103`) and a `depends_on` naming no project
/// (`CBK-0201`), each with a code, what, why, fix and location.
pub fn assemble(
    contract: &Contract,
    contract_text: Option<&str>,
    found: &Discovered,
) -> Result<Workspace, Vec<Diagnostic>> {
    let locator = Locator::new(contract_text);
    let mut diagnostics = Vec::new();
    let kind_matches = |id: &str| -> Vec<&str> {
        contract
            .kinds
            .iter()
            .filter(|(_, kind)| kind.paths.iter().any(|glob| glob_matches(glob, id)))
            .map(|(name, _)| name.as_str())
            .collect()
    };
    let mode_of = |ecosystem: &str| {
        contract
            .ecosystems
            .get(ecosystem)
            .and_then(|e| e.projects)
            .unwrap_or(if ecosystem == "cargo" {
                EcosystemProjects::Workspace
            } else {
                EcosystemProjects::Members
            })
    };

    // Which directory belongs to which project.
    let mut workspaces: Vec<_> = found.workspaces.iter().collect();
    workspaces.sort_by(|a, b| (&a.root, &a.ecosystem).cmp(&(&b.root, &b.ecosystem)));
    let mut drafts: BTreeMap<String, Draft> = BTreeMap::new();
    let mut dir_project: BTreeMap<String, String> = BTreeMap::new();
    let mut skipped: BTreeSet<(String, String)> = BTreeSet::new();
    let mut whole_projects: BTreeSet<String> = BTreeSet::new();
    for ws in &workspaces {
        let whole = mode_of(&ws.ecosystem) == EcosystemProjects::Workspace;
        if whole && !dir_project.contains_key(&ws.root) {
            let draft = drafts.entry(ws.root.clone()).or_default();
            draft
                .manifests
                .insert((ws.manifest.clone(), ws.ecosystem.clone()));
            dir_project.insert(ws.root.clone(), ws.root.clone());
            whole_projects.insert(ws.root.clone());
            for member in &ws.members {
                dir_project
                    .entry(member.clone())
                    .or_insert_with(|| ws.root.clone());
            }
        } else if !whole && !ws.root_is_package {
            // A shell around its members is a project only when a kind claims it.
            if kind_matches(&ws.root).is_empty() {
                skipped.insert((ws.ecosystem.clone(), ws.root.clone()));
            } else {
                drafts
                    .entry(ws.root.clone())
                    .or_default()
                    .manifests
                    .insert((ws.manifest.clone(), ws.ecosystem.clone()));
                dir_project.insert(ws.root.clone(), ws.root.clone());
            }
        }
    }
    for package in &found.packages {
        if skipped.contains(&(package.ecosystem.clone(), package.dir.clone())) {
            continue;
        }
        let id = dir_project
            .entry(package.dir.clone())
            .or_insert_with(|| package.dir.clone())
            .clone();
        let whole = whole_projects.contains(&id);
        let draft = drafts.entry(id).or_default();
        if !package.name.is_empty() {
            draft
                .aliases
                .insert(format!("{}:{}", package.ecosystem, package.name));
            if whole {
                draft
                    .members
                    .insert((package.name.clone(), package.dir.clone()));
            }
        }
        draft
            .manifests
            .insert((package.manifest.clone(), package.ecosystem.clone()));
        draft.languages.extend(package.languages.iter().cloned());
    }

    // Kinds, tags, languages.
    let mut projects = Vec::new();
    for (id, draft) in drafts {
        let matching = kind_matches(&id);
        let kind = matching.first().copied();
        if matching.len() > 1 {
            diagnostics.push(overlap(&id, &matching, &locator));
        }
        let mut tags = BTreeSet::new();
        let mut languages = draft.languages;
        if let Some(definition) = kind.and_then(|name| contract.kinds.get(name)) {
            tags.extend(definition.tags.iter().cloned());
            if let Some(language) = &definition.language {
                languages = BTreeSet::from([language.clone()]);
            }
        }
        for (key, extra) in &contract.project {
            if glob_matches(key, &id) || draft.aliases.contains(key) {
                tags.extend(extra.tags.iter().cloned());
            }
        }
        projects.push(Project {
            id,
            aliases: draft.aliases.into_iter().collect(),
            kind: kind.map(str::to_owned),
            tags: tags.into_iter().collect(),
            languages: languages.into_iter().collect(),
            manifests: draft
                .manifests
                .into_iter()
                .map(|(path, ecosystem)| ManifestRef { ecosystem, path })
                .collect(),
            members: draft
                .members
                .into_iter()
                .map(|(name, path)| Member { name, path })
                .collect(),
        });
    }

    // Edges from the manifests.
    let mut edges = Vec::new();
    for edge in &found.edges {
        let ends = (edge.ecosystem.clone(), edge.from.clone());
        let to_ends = (edge.ecosystem.clone(), edge.to.clone());
        if skipped.contains(&ends) || skipped.contains(&to_ends) {
            continue;
        }
        let (Some(from), Some(to)) = (dir_project.get(&edge.from), dir_project.get(&edge.to))
        else {
            continue;
        };
        if from == to {
            continue;
        }
        edges.push(Edge {
            from: from.clone(),
            to: to.clone(),
            scope: edge.scope,
            version_req: edge.version_req.clone(),
            ecosystem: Some(edge.ecosystem.clone()),
            source: EdgeSource::Manifest {
                path: edge.manifest.clone(),
                line: edge.line,
            },
        });
    }

    // Edges declared in the contract.
    let by_alias: BTreeMap<&str, &str> = projects
        .iter()
        .flat_map(|p| p.aliases.iter().map(|a| (a.as_str(), p.id.as_str())))
        .collect();
    let resolve = |target: &str| -> Option<&str> {
        let by_id = |name: &str| {
            projects
                .iter()
                .find(|p| p.id == name)
                .map(|p| p.id.as_str())
                .or_else(|| by_alias.get(name).copied())
        };
        by_id(target).or_else(|| {
            let (head, member) = target.split_once(':')?;
            let id = by_id(head)?;
            projects
                .iter()
                .find(|p| p.id == id && p.members.iter().any(|m| m.name == member))
                .map(|p| p.id.as_str())
        })
    };
    for (key, extra) in &contract.project {
        let froms: Vec<&str> = projects
            .iter()
            .filter(|p| glob_matches(key, &p.id) || p.aliases.iter().any(|a| a == key))
            .map(|p| p.id.as_str())
            .collect();
        for (index, target) in extra.depends_on.iter().enumerate() {
            let at = [
                Step::Key("project"),
                Step::Key(key),
                Step::Key("depends_on"),
                Step::Index(index),
            ];
            match resolve(target) {
                Some(to) => {
                    for from in froms.iter().filter(|from| **from != to) {
                        edges.push(Edge {
                            from: (*from).to_owned(),
                            to: to.to_owned(),
                            scope: Scope::Runtime,
                            version_req: None,
                            ecosystem: None,
                            source: EdgeSource::Declared {
                                path: CONTRACT_FILE.to_owned(),
                                line: locator.line(&at),
                            },
                        });
                    }
                }
                None if !froms.is_empty() => diagnostics.push(Diagnostic::new(
                    codes::UNKNOWN_DEPENDENCY,
                    format!("`depends_on` of `{key}` names `{target}`, which is no project"),
                    "a declared edge points at a project of the repository",
                    "use a project path, an alias such as `cargo:name`, or `project:member`",
                    locator.location(&at),
                )),
                None => {}
            }
        }
    }

    // Notices.
    let severity = if contract.policy.as_ref().and_then(|p| p.classify) == Some(Classify::All) {
        Severity::Warning
    } else {
        Severity::Info
    };
    let notices: Vec<Notice> = projects
        .iter()
        .filter(|p| p.kind.is_none())
        .map(|p| Notice {
            severity,
            code: codes::UNCLASSIFIED.to_owned(),
            project: p.id.clone(),
            message: format!("`{}` has a recognised manifest but matches no kind", p.id),
        })
        .collect();

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    edges.sort_by(|a, b| a.order().cmp(&b.order()));
    edges.dedup();
    Ok(Workspace {
        schema: SCHEMA.to_owned(),
        projects,
        edges,
        notices,
    })
}

fn overlap(id: &str, kinds: &[&str], locator: &Locator<'_>) -> Diagnostic {
    let names: Vec<String> = kinds.iter().map(|k| format!("`{k}`")).collect();
    let listed = match names.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => names.join(""),
    };
    let at = kinds.first().and_then(|first| {
        locator.location(&[Step::Key("kinds"), Step::Key(first), Step::Key("paths")])
    });
    Diagnostic::new(
        contract_codes::OVERLAPPING_KINDS,
        format!("project `{id}` matches kinds {listed}"),
        "a path may match at most one kind",
        "narrow one of the globs, or merge the kinds",
        at,
    )
}
