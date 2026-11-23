//! `deps.rule`: `deny`, `allow` and `allow_only` over the edges between projects. These are
//! rules on project edges (manifests and `depends_on`), not import rules inside a package.

use std::collections::BTreeMap;

use codebase_model::{CONTRACT_FILE, Edge, EdgeSource, Finding, Project};

use crate::codes;
use crate::config::{DepsRule, EdgeSel};
use crate::index::Ctx;
use crate::meta::Place;

fn any(selectors: &[crate::Selector], project: &Project) -> bool {
    selectors.iter().any(|s| s.matches(project))
}

fn ends<'a>(
    sel: &EdgeSel,
    by_id: &BTreeMap<&str, &'a Project>,
    edge: &Edge,
) -> Option<(&'a Project, &'a Project)> {
    let from = by_id.get(edge.from.as_str())?;
    let to = by_id.get(edge.to.as_str())?;
    (any(&sel.from, from) && any(&sel.to, to)).then_some((*from, *to))
}

fn place(edge: &Edge) -> (&str, Option<u32>) {
    match &edge.source {
        EdgeSource::Manifest { path, line } => (path.as_str(), Some(*line)),
        EdgeSource::Declared { path, line } => (path.as_str(), *line),
    }
}

pub(crate) fn run(ctx: &Ctx<'_>, rule: &DepsRule, out: &mut Vec<Finding>) {
    let workspace = ctx.input.workspace;
    let by_id: BTreeMap<&str, &Project> = workspace
        .projects
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();
    for edge in &workspace.edges {
        if !ctx.is_affected(&edge.from) {
            continue;
        }
        let (path, line) = place(edge);
        let path = if path.is_empty() { CONTRACT_FILE } else { path };
        if let Some(deny) = &rule.deny
            && ends(deny, &by_id, edge).is_some()
        {
            let exempt = rule
                .allow
                .as_ref()
                .is_some_and(|allow| ends(allow, &by_id, edge).is_some());
            if !exempt {
                out.push(rule.meta.finding(
                    codes::DEPS_DENY,
                    format!("`{}` depends on `{}`", edge.from, edge.to),
                    "this dependency is forbidden by the rule",
                    format!(
                        "remove the dependency on `{}` from `{path}`, or add an `allow` for it to rule `{}`",
                        edge.to, rule.meta.id
                    ),
                    Place::file(Some(&edge.from), path, line),
                ));
            }
        }
        if let Some(only) = &rule.allow_only
            && let Some(from) = by_id.get(edge.from.as_str())
            && any(&only.from, from)
        {
            let allowed = by_id
                .get(edge.to.as_str())
                .is_some_and(|to| any(&only.to, to));
            if !allowed {
                out.push(rule.meta.finding(
                    codes::DEPS_ALLOW_ONLY,
                    format!(
                        "`{}` depends on `{}`, which is not one of {}",
                        edge.from, edge.to, only.to_text
                    ),
                    "projects of this kind may depend on these only",
                    format!(
                        "remove the dependency on `{}` from `{path}`, or add it to `allow_only.to` of rule `{}`",
                        edge.to, rule.meta.id
                    ),
                    Place::file(Some(&edge.from), path, line),
                ));
            }
        }
    }
}
