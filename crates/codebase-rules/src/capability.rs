//! The built-in rule `capability-missing` (DEC-0071, `design/19` section 3): a project whose
//! kind requires a capability must have an engine that provides it, or a waiver (DEC-0017).
//! The rule reads the lines `codebase capabilities` prints, which the caller resolved from the
//! layers; it looks for no tool and runs none.

use codebase_model::contract::{CapabilityLine, ProjectLine, Status};
use codebase_model::{Finding, Project};

use crate::codes;
use crate::meta::{Meta, Place};

/// The id of the rule.
pub(crate) const ID: &str = "capability-missing";

/// The date the rule becomes an error, as the other rules of the base layer (`becomes_error`).
pub(crate) const BECOMES_ERROR: &str = "2027-03-01";

/// One finding for each required capability of the `projects` that has no engine providing it
/// and no active waiver. `lines` are matched to `projects` by id: a line of a project that is
/// not among them (not affected by the staged files) says nothing.
pub(crate) fn run(
    meta: &Meta,
    projects: &[&Project],
    lines: &[ProjectLine],
    out: &mut Vec<Finding>,
) {
    for line in lines {
        if !projects.iter().any(|project| project.id == line.project) {
            continue;
        }
        for capability in &line.capabilities {
            if let Some(finding) = finding(meta, line, capability) {
                out.push(finding);
            }
        }
    }
}

fn finding(meta: &Meta, line: &ProjectLine, capability: &CapabilityLine) -> Option<Finding> {
    let name = &capability.capability;
    let project = &line.project;
    let kind = line
        .kind
        .as_deref()
        .map_or_else(String::new, |kind| format!(" (kind `{kind}`)"));
    let mut message = match (capability.status, capability.engine.as_deref()) {
        (Status::Ok | Status::Waived, _) => return None,
        (Status::NoEngine, _) => {
            format!(
                "`{project}`{kind} requires the capability `{name}`, and no engine is chosen for it"
            )
        }
        (Status::EngineDoesNotProvide, Some(engine)) => format!(
            "`{project}`{kind} requires the capability `{name}`, and the engine `{engine}` does not provide it"
        ),
        (Status::EngineDoesNotProvide, None) => format!(
            "`{project}`{kind} requires the capability `{name}`, and its engine does not provide it"
        ),
    };
    if let Some(expired) = &capability.waiver_expired {
        message.push_str(&format!("; its waiver ended on {expired}"));
    }
    let fix = format!(
        "choose an engine with `[capabilities.{name}] engine = \"<engine>\"` in codebase.toml (`codebase capabilities --project {project}` shows what resolves), or waive it with `[project.\"{project}\".capabilities] {name} = {{ waive = \"<why>\", expires = \"YYYY-MM-DD\", owner = \"@<who>\" }}`"
    );
    Some(meta.finding(
        codes::CAPABILITY_MISSING,
        message,
        "a kind that requires a capability has an engine that provides it, or a waiver with an owner and an expiry",
        fix,
        Place {
            project: Some(project),
            path: None,
            line: None,
        },
    ))
}
