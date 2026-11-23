//! What every rule says about itself: its id, severity, message and fix, and how a finding
//! is made from them.

use codebase_model::Finding;
use codebase_model::contract::{Date, Rule, Severity};

/// The identity and the wording of a rule.
#[derive(Clone, Debug)]
pub(crate) struct Meta {
    pub(crate) id: String,
    /// The severity of its findings today: `becomes_error` has been applied.
    pub(crate) severity: Severity,
    /// The date the rule becomes an error, while it is still ahead.
    pub(crate) pending: Option<Date>,
    /// The rule's own `message`: why it exists.
    pub(crate) message: Option<String>,
    /// The rule's own `fix`, a template.
    pub(crate) fix: Option<String>,
    pub(crate) locked: bool,
}

impl Meta {
    pub(crate) fn new(
        id: &str,
        declared: Option<Severity>,
        policy: Option<Severity>,
        becomes_error: Option<&str>,
        now: Date,
    ) -> Self {
        let base = declared.or(policy).unwrap_or(Severity::Error);
        let date = becomes_error.and_then(Date::parse);
        let (severity, pending) = match date {
            Some(date) if now < date => (Severity::Warning, Some(date)),
            Some(_) => (Severity::Error, None),
            None => (base, None),
        };
        Self {
            id: id.to_owned(),
            severity,
            pending,
            message: None,
            fix: None,
            locked: false,
        }
    }

    /// The meta of a `[[rule]]`.
    pub(crate) fn of_rule(rule: &Rule, policy: Option<Severity>, now: Date) -> Self {
        Self {
            message: rule.message.clone(),
            fix: rule.fix.clone(),
            locked: rule.locked == Some(true),
            ..Self::new(
                &rule.id,
                rule.severity,
                policy,
                rule.becomes_error.as_deref(),
                now,
            )
        }
    }

    /// The meta of a built-in rule: severity from the policy only.
    pub(crate) fn built_in(id: &str, policy: Option<Severity>, now: Date) -> Self {
        Self::new(id, None, policy, None, now)
    }

    /// A finding of this rule. `why` and `fix` are the defaults the rule's own `message` and
    /// `fix` replace; `{{ project.path }}`, `{{ project.name }}` and `{{ path }}` are filled in.
    pub(crate) fn finding(
        &self,
        code: &str,
        message: String,
        default_why: &str,
        default_fix: String,
        place: Place<'_>,
    ) -> Finding {
        let mut why = self
            .message
            .clone()
            .unwrap_or_else(|| default_why.to_owned());
        if let Some(date) = self.pending {
            why.push_str(&format!(" This becomes an error on {date}."));
        }
        let fix = self.fix.as_ref().map_or(default_fix, |template| {
            substitute(template, place.project, place.path)
        });
        let mut finding = Finding::new(&self.id, code, self.severity, message, why, fix);
        finding.project = place.project.map(str::to_owned);
        finding.path = place.path.map(str::to_owned);
        finding.line = place.line;
        finding
    }
}

/// Where a finding is.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Place<'a> {
    pub(crate) project: Option<&'a str>,
    pub(crate) path: Option<&'a str>,
    pub(crate) line: Option<u32>,
}

impl<'a> Place<'a> {
    pub(crate) fn file(project: Option<&'a str>, path: &'a str, line: Option<u32>) -> Self {
        Self {
            project,
            path: Some(path),
            line,
        }
    }
}

fn substitute(template: &str, project: Option<&str>, path: Option<&str>) -> String {
    let id = project.unwrap_or(".");
    let name = id.rsplit('/').next().unwrap_or(id);
    let mut out = template.to_owned();
    for (key, value) in [
        ("project.path", id),
        ("project.name", name),
        ("path", path.unwrap_or("")),
    ] {
        out = out
            .replace(&format!("{{{{ {key} }}}}"), value)
            .replace(&format!("{{{{{key}}}}}"), value);
    }
    out
}
