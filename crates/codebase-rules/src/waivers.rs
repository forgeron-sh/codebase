//! Waivers (DEC-0017, design/03 section 7): a rule switched off for a while, with an owner and
//! an end date.
//!
//! - An active waiver removes the findings of its rule (for its project, when it names one).
//! - An expired waiver is an error that names its owner, and the rule applies again.
//!   A waiver is active on the day it expires and expired the day after.
//! - A waiver of a locked rule is an error (DEC-0016) and has no effect.
//! - A waiver that matches nothing is an `info`, so that waivers do not rot.

use std::collections::BTreeSet;

use codebase_model::contract::{Date, Severity, Waiver};
use codebase_model::{CONTRACT_FILE, Finding, Locator, Project, Step, glob_matches};

use crate::Input;
use crate::codes;

/// The findings split by what the waivers say.
pub(crate) struct Applied {
    pub(crate) kept: Vec<Finding>,
    pub(crate) waived: Vec<Finding>,
    /// Findings about the waivers themselves.
    pub(crate) issues: Vec<Finding>,
}

fn names_project(waiver: &Waiver, finding: &Finding, projects: &[Project]) -> bool {
    let Some(wanted) = waiver.project.as_deref() else {
        return true;
    };
    let Some(id) = finding.project.as_deref() else {
        return false;
    };
    glob_matches(wanted, id)
        || projects
            .iter()
            .any(|p| p.id == id && p.aliases.iter().any(|a| a == wanted))
}

/// Applies the waivers of the contract to `findings`. `locked` and `known` are the ids of the
/// locked rules and of every rule that exists. `report_unused` is false when only part of the
/// repository was looked at (`--staged`): a waiver cannot be called unused then.
pub(crate) fn apply(
    input: &Input<'_>,
    locked: &BTreeSet<String>,
    known: &BTreeSet<String>,
    findings: Vec<Finding>,
    report_unused: bool,
) -> Applied {
    let locator = Locator::new(input.contract_text);
    let mut kept = findings;
    let mut waived = Vec::new();
    let mut issues = Vec::new();
    for (index, waiver) in input.contract.waiver.iter().enumerate() {
        let line = locator.line(&[Step::Key("waiver"), Step::Index(index)]);
        let Some(rule) = waiver.rule.as_deref() else {
            continue;
        };
        let owner = waiver.owner.as_deref().unwrap_or("nobody");
        let expires = waiver.expires.as_deref().and_then(Date::parse);
        let issue =
            |name: &str, code: &str, severity: Severity, what: String, why: &str, fix: String| {
                let mut finding =
                    Finding::new(name, code, severity, what, why, fix).at(CONTRACT_FILE, line);
                finding.project = None;
                finding
            };
        if locked.contains(rule) {
            issues.push(issue(
                "waiver-locked",
                codes::WAIVER_LOCKED,
                Severity::Error,
                format!("rule `{rule}` is locked and cannot be waived (waiver of {owner})"),
                "a locked rule cannot be removed, waived or downgraded by a repository (DEC-0016, DEC-0017)",
                format!("delete the waiver of `{rule}` from codebase.toml, or ask the owner of the layer that locks the rule"),
            ));
            continue;
        }
        if let Some(date) = expires
            && date < input.now
        {
            issues.push(issue(
                "waiver-expired",
                codes::WAIVER_EXPIRED,
                Severity::Error,
                format!("the waiver of `{rule}` expired on {date}; {owner} answers for it"),
                "an expired waiver no longer switches the rule off (DEC-0017)",
                format!("fix what `{rule}` reports, or renew the waiver: set `expires` to a later date at most 90 days away and tell {owner}"),
            ));
            continue;
        }
        let (hit, rest): (Vec<Finding>, Vec<Finding>) = kept.into_iter().partition(|finding| {
            finding.rule == rule && names_project(waiver, finding, &input.workspace.projects)
        });
        kept = rest;
        if hit.is_empty() && report_unused {
            let why = if known.contains(rule) {
                format!("the waiver of `{rule}` matches no finding")
            } else {
                format!("the waiver names `{rule}`, which is no rule of this repository")
            };
            issues.push(issue(
                "waiver-unused",
                codes::WAIVER_UNUSED,
                Severity::Info,
                why,
                "a waiver that matches nothing is dead weight",
                format!("delete the waiver of `{rule}` from codebase.toml"),
            ));
        }
        waived.extend(hit);
    }
    Applied {
        kept,
        waived,
        issues,
    }
}
