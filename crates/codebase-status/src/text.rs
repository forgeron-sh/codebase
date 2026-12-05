//! The text form of the report: one line or one short list per field.

use std::collections::BTreeMap;

use crate::{Behind, Status, StatusReport};

/// One line of the text.
fn emit(out: &mut String, line: std::fmt::Arguments<'_>) {
    out.push_str(&line.to_string());
    out.push('\n');
}

/// `1 error`, `2 errors`.
fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// `app 1, package 2`, in the order of the keys.
fn counts(map: &BTreeMap<String, usize>) -> String {
    map.iter()
        .map(|(key, count)| format!("{key} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn behind(latest: &str, behind: Option<Behind>) -> String {
    match behind {
        Some(Behind { major: true, .. }) => format!(" -> {latest} (breaking update available)"),
        Some(Behind { minor: true, .. }) => format!(" -> {latest} (update available)"),
        Some(Behind { .. }) => format!(" -> {latest} (up to date)"),
        None => format!(" -> {latest}"),
    }
}

/// A heading with its count, and the lines below it (`layers (0)` has none).
fn section(out: &mut String, heading: &str, lines: &[String]) {
    if lines.is_empty() {
        emit(out, format_args!("{heading} (0)"));
        return;
    }
    emit(out, format_args!("{heading} ({}):", lines.len()));
    for line in lines {
        emit(out, format_args!("  {line}"));
    }
}

pub(crate) fn render(report: &StatusReport) -> String {
    let mut out = String::new();
    let repo = &report.repo;
    let name = match (&repo.owner, &repo.name) {
        (Some(owner), Some(name)) => format!("{owner}/{name}"),
        (None, Some(name)) => name.clone(),
        (Some(_) | None, None) => "-".to_owned(),
    };
    let forge = match repo.forge {
        crate::Forge::Github => "github",
        crate::Forge::Unknown => "unknown",
    };
    emit(&mut out, format_args!("repository: {name} ({forge})"));
    let commit: String = repo.commit.chars().take(12).collect();
    match &repo.default_branch {
        Some(branch) => {
            emit(
                &mut out,
                format_args!("commit: {commit} on {branch} at {}", repo.at),
            );
        }
        None => {
            emit(&mut out, format_args!("commit: {commit} at {}", repo.at));
        }
    }
    emit(
        &mut out,
        format_args!(
            "codebase: {}, contract schema {}",
            report.codebase.version, report.codebase.schema
        ),
    );
    let conformance = &report.conformance;
    match conformance.status {
        Status::Error => {
            emit(
                &mut out,
                format_args!(
                    "conformance: error: {}",
                    conformance.error.as_deref().unwrap_or("unknown")
                ),
            );
        }
        Status::Conform | Status::Nonconform => {
            let word = match conformance.status {
                Status::Nonconform => "nonconform",
                Status::Conform | Status::Error => "conform",
            };
            emit(
                &mut out,
                format_args!(
                    "conformance: {word}, {}, {}, {} evaluated",
                    plural(conformance.errors, "error"),
                    plural(conformance.warnings, "warning"),
                    plural(conformance.rules_evaluated, "rule"),
                ),
            );
        }
    }
    let layers: Vec<String> = report
        .layers
        .iter()
        .map(|layer| {
            let mut line = format!("{} {}", layer.source, layer.version);
            if let Some(latest) = &layer.latest {
                line.push_str(&behind(latest, layer.behind));
            }
            line
        })
        .collect();
    section(&mut out, "layers", &layers);
    let findings: Vec<String> = report
        .findings
        .iter()
        .map(|finding| {
            let severity = match finding.severity {
                crate::Severity::Error => "error",
                crate::Severity::Warning => "warning",
                crate::Severity::Info => "info",
            };
            let project = finding
                .project
                .as_ref()
                .map_or_else(String::new, |project| format!(" {project}"));
            format!("{severity} {}{project} x{}", finding.rule, finding.count)
        })
        .collect();
    section(&mut out, "findings", &findings);
    let waivers: Vec<String> = report
        .waivers
        .iter()
        .map(|waiver| {
            let project = waiver
                .project
                .as_ref()
                .map_or_else(String::new, |project| format!(" {project}"));
            let expired = if waiver.expired { ", expired" } else { "" };
            format!(
                "{}{project} expires {}, owner {}{expired}",
                waiver.rule, waiver.expires, waiver.owner
            )
        })
        .collect();
    section(&mut out, "waivers", &waivers);
    let toolchains: Vec<String> = report
        .toolchains
        .iter()
        .map(|tool| {
            let tofu = if tool.tofu {
                " (trusted on first use)"
            } else {
                ""
            };
            format!("{} {}{tofu}", tool.name, tool.version)
        })
        .collect();
    section(&mut out, "toolchains", &toolchains);
    let projects = &report.projects;
    let mut line = format!("projects: {}", projects.count);
    if !projects.by_kind.is_empty() {
        line.push_str(&format!("; kinds: {}", counts(&projects.by_kind)));
    }
    if !projects.by_language.is_empty() {
        line.push_str(&format!("; languages: {}", counts(&projects.by_language)));
    }
    emit(&mut out, format_args!("{line}"));
    if let Some(url) = &report.ci.run_url {
        emit(&mut out, format_args!("ci: {url}"));
    }
    out
}
