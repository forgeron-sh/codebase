//! The pure helpers that fill the report from what the command reads.

use std::collections::BTreeMap;

use crate::{Behind, FindingCount, Projects, Severity, WaiverEntry};

/// A finding as `codebase check` reports it: only its rule, severity and project are kept, the
/// message and the path are read and dropped.
#[derive(Clone, Debug)]
pub struct FindingInput {
    pub rule: String,
    pub severity: Severity,
    pub project: Option<String>,
    pub path: Option<String>,
    pub message: String,
}

/// A waiver of the contract: its reason is read and dropped.
#[derive(Clone, Debug)]
pub struct WaiverInput {
    pub rule: String,
    pub project: Option<String>,
    pub reason: Option<String>,
    /// `YYYY-MM-DD`.
    pub expires: String,
    pub owner: String,
}

/// A project of the workspace model.
#[derive(Clone, Debug)]
pub struct ProjectInput {
    pub kind: Option<String>,
    pub languages: Vec<String>,
}

/// A remote URL read: the host and the two last segments of its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub host: String,
    pub owner: String,
    pub name: String,
}

impl Behind {
    /// From what `check-update` knows of a layer: a breaking update is `major`, any other
    /// update is `minor`, none is neither.
    #[must_use]
    pub const fn of(behind: bool, breaking: bool) -> Self {
        Self {
            minor: behind && !breaking,
            major: behind && breaking,
        }
    }
}

/// One entry for every `(rule, severity, project)`, with its count, in that order.
#[must_use]
pub fn tally(findings: &[FindingInput]) -> Vec<FindingCount> {
    let mut counts: BTreeMap<(&str, Severity, Option<&str>), usize> = BTreeMap::new();
    for finding in findings {
        let key = (
            finding.rule.as_str(),
            finding.severity,
            finding.project.as_deref(),
        );
        let count = counts.entry(key).or_insert(0);
        *count = count.saturating_add(1);
    }
    counts
        .into_iter()
        .map(|((rule, severity, project), count)| FindingCount {
            rule: rule.to_owned(),
            severity,
            project: project.map(str::to_owned),
            count,
        })
        .collect()
}

/// Every waiver, in the order given, without its reason. One whose date is before `today`
/// (`YYYY-MM-DD`, compared as text) has expired.
#[must_use]
pub fn waivers(inputs: &[WaiverInput], today: &str) -> Vec<WaiverEntry> {
    inputs
        .iter()
        .map(|waiver| WaiverEntry {
            rule: waiver.rule.clone(),
            project: waiver.project.clone(),
            expires: waiver.expires.clone(),
            owner: waiver.owner.clone(),
            expired: waiver.expires.as_str() < today,
        })
        .collect()
}

/// The projects counted by kind and by language.
#[must_use]
pub fn projects(inputs: &[ProjectInput]) -> Projects {
    let mut out = Projects {
        count: inputs.len(),
        ..Projects::default()
    };
    let add = |map: &mut BTreeMap<String, usize>, key: &str| {
        let count = map.entry(key.to_owned()).or_insert(0);
        *count = count.saturating_add(1);
    };
    for project in inputs {
        add(&mut out.by_kind, project.kind.as_deref().unwrap_or("none"));
        if project.languages.is_empty() {
            add(&mut out.by_language, "none");
        }
        for language in &project.languages {
            add(&mut out.by_language, language);
        }
    }
    out
}

/// `seconds` after the Unix epoch as `YYYY-MM-DDThh:mm:ssZ`; `None` when out of range.
#[must_use]
pub fn rfc3339_utc(seconds: i64) -> Option<String> {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian, H. Hinnant).
    let z = days.checked_add(719_468)?;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = era.checked_mul(400)?.checked_add(year_of_era)? + i64::from(month <= 2);
    if !(0..=9999).contains(&year) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}

/// The host, owner and name of a remote URL: `https://host/owner/name(.git)`,
/// `ssh://git@host/owner/name.git` or `git@host:owner/name.git`. A path on this machine, or a
/// URL with fewer than two segments, is `None`.
#[must_use]
pub fn parse_remote(url: &str) -> Option<Remote> {
    let url = url.trim();
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        None => {
            let (head, path) = url.split_once(':')?;
            if head.contains('/') {
                return None;
            }
            (head, path)
        }
    };
    // `user:token@host:port` and `git@host`: keep the host name alone.
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let mut segments = path.trim_matches('/').split('/').rev();
    let name = segments.next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    let owner = segments.next()?;
    if host.is_empty() || owner.is_empty() || name.is_empty() {
        return None;
    }
    Some(Remote {
        host: host.to_ascii_lowercase(),
        owner: owner.to_owned(),
        name: name.to_owned(),
    })
}

/// The page of the CI run: `<server>/<repository>/actions/runs/<run id>`.
#[must_use]
pub fn ci_run_url(server: &str, repository: &str, run_id: &str) -> String {
    format!(
        "{}/{repository}/actions/runs/{run_id}",
        server.trim_end_matches('/')
    )
}
