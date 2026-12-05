//! Which engine provides a capability of a project, and which level of the contract decided
//! (DEC-0071, `design/19` section 3). Pure: it reads the model and the tables it is given, and
//! never looks for, installs or runs a tool.
//!
//! The order is the project's own table, its kind, the repository, the layers (the last layer
//! of `extends` first, as a later layer overrides an earlier one, DEC-0016), then the
//! `recommended_engine` of the capability. The first level that names an engine decides.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::capability::{CapabilityFile, EngineFile};
use crate::date::Date;
use crate::schema::{CapabilityChoice, OneOrMany, Prefer, ProjectCapability};

/// The value of the `schema` field of `codebase capabilities --json`.
pub const REPORT_SCHEMA: &str = "codebase-capabilities/1";

/// The word `engine = ` that stands for the engine a capability recommends.
pub const RECOMMENDED: &str = "recommended";

/// The capabilities and the engines the layers define, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CapabilityModel {
    pub capabilities: BTreeMap<String, CapabilityFile>,
    pub engines: BTreeMap<String, EngineFile>,
}

/// What a level of the contract says about one capability.
#[derive(Clone, Copy, Debug, Default)]
pub struct Say<'a> {
    pub engine: Option<&'a OneOrMany>,
    pub prefer: Option<Prefer>,
}

impl<'a> From<&'a CapabilityChoice> for Say<'a> {
    fn from(choice: &'a CapabilityChoice) -> Self {
        Self {
            engine: choice.engine.as_ref(),
            prefer: choice.prefer,
        }
    }
}

impl<'a> From<&'a ProjectCapability> for Say<'a> {
    fn from(choice: &'a ProjectCapability) -> Self {
        Self {
            engine: choice.engine.as_ref(),
            prefer: choice.prefer,
        }
    }
}

/// The tables that can name an engine for one capability of one project.
#[derive(Clone, Debug, Default)]
pub struct Levels<'a> {
    pub project: Option<&'a ProjectCapability>,
    pub kind: Option<&'a CapabilityChoice>,
    pub repository: Option<&'a CapabilityChoice>,
    /// The layers in the order of `extends`, each with its source as `extends` names it.
    pub layers: Vec<(&'a str, &'a CapabilityChoice)>,
}

/// Which level decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Project,
    Kind,
    Repository,
    /// A layer, by its source.
    Layer(String),
    /// The `recommended_engine` of the capability, no level having named one.
    Recommended,
}

impl Level {
    /// `project`, `kind`, `repository`, `layer` or `recommended`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Kind => "kind",
            Self::Repository => "repository",
            Self::Layer(_) => "layer",
            Self::Recommended => "recommended",
        }
    }
}

/// What `codebase capabilities` says about one capability of one project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Ok,
    NoEngine,
    Waived,
    EngineDoesNotProvide,
}

/// An active waiver (DEC-0017).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct WaiverInfo {
    pub reason: String,
    /// `YYYY-MM-DD`.
    pub expires: String,
    pub owner: String,
}

/// The engine of one capability of one project, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub capability: String,
    /// The engine, when a level named one or the capability recommends one.
    pub engine: Option<String>,
    pub decided_by: Option<Level>,
    pub status: Status,
    pub prefer: Option<Prefer>,
    pub waiver: Option<WaiverInfo>,
    /// A waiver that is over: it excuses nothing, and is shown so that it is noticed.
    pub expired_waiver: Option<String>,
}

fn first_engine(say: &Say<'_>) -> Option<String> {
    match say.engine? {
        OneOrMany::One(name) => Some(name.clone()),
        OneOrMany::Many(names) => names.first().cloned(),
    }
}

/// Resolves `capability` for a project whose tables are `levels`. `today` decides whether a
/// waiver is still in force; without it every waiver is.
#[must_use]
pub fn resolve(
    capability: &str,
    model: &CapabilityModel,
    levels: &Levels<'_>,
    today: Option<Date>,
) -> Resolution {
    let mut named: Vec<(Level, Say<'_>)> = Vec::new();
    if let Some(project) = levels.project {
        named.push((Level::Project, project.into()));
    }
    if let Some(kind) = levels.kind {
        named.push((Level::Kind, kind.into()));
    }
    if let Some(repository) = levels.repository {
        named.push((Level::Repository, repository.into()));
    }
    for (source, layer) in levels.layers.iter().rev() {
        named.push((Level::Layer((*source).to_owned()), (*layer).into()));
    }
    let definition = model.capabilities.get(capability);
    let mut engine = None;
    let mut decided_by = None;
    for (level, say) in &named {
        if let Some(name) = first_engine(say) {
            engine = Some(name);
            decided_by = Some(level.clone());
            break;
        }
    }
    if engine.as_deref() == Some(RECOMMENDED) {
        engine = definition.and_then(|d| d.recommended_engine.clone());
    } else if engine.is_none()
        && let Some(recommended) = definition.and_then(|d| d.recommended_engine.clone())
    {
        engine = Some(recommended);
        decided_by = Some(Level::Recommended);
    }
    let prefer = named.iter().find_map(|(_, say)| say.prefer);
    let mut waiver = None;
    let mut expired_waiver = None;
    if let Some(project) = levels.project
        && let (Some(reason), Some(expires), Some(owner)) =
            (&project.waive, &project.expires, &project.owner)
    {
        let over = match (today, Date::parse(expires)) {
            (Some(today), Some(date)) => date < today,
            _ => false,
        };
        if over {
            expired_waiver = Some(expires.clone());
        } else {
            waiver = Some(WaiverInfo {
                reason: reason.clone(),
                expires: expires.clone(),
                owner: owner.clone(),
            });
        }
    }
    let status = if waiver.is_some() {
        Status::Waived
    } else {
        match &engine {
            None => Status::NoEngine,
            Some(name) => {
                let provides = model
                    .engines
                    .get(name)
                    .is_some_and(|e| e.provides.iter().any(|p| p == capability));
                if provides {
                    Status::Ok
                } else {
                    Status::EngineDoesNotProvide
                }
            }
        }
    };
    Resolution {
        capability: capability.to_owned(),
        engine,
        decided_by,
        status,
        prefer,
        waiver,
        expired_waiver,
    }
}

/// One capability of one project, as `codebase capabilities --json` prints it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CapabilityLine {
    pub capability: String,
    /// The engine, or null when none resolves.
    pub engine: Option<String>,
    /// `project`, `kind`, `repository`, `layer` or `recommended`; null without an engine.
    pub decided_by: Option<String>,
    /// The layer that decided, as `extends` names it, when `decided_by` is `layer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiver: Option<WaiverInfo>,
    /// The date of a waiver that is over, shown because it excuses nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiver_expired: Option<String>,
}

impl From<&Resolution> for CapabilityLine {
    fn from(resolution: &Resolution) -> Self {
        Self {
            capability: resolution.capability.clone(),
            engine: resolution.engine.clone(),
            decided_by: resolution.decided_by.as_ref().map(|l| l.name().to_owned()),
            layer: match &resolution.decided_by {
                Some(Level::Layer(source)) => Some(source.clone()),
                _ => None,
            },
            status: resolution.status,
            waiver: resolution.waiver.clone(),
            waiver_expired: resolution.expired_waiver.clone(),
        }
    }
}

/// One project of the report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ProjectLine {
    pub project: String,
    /// The kind of the project, or null.
    pub kind: Option<String>,
    /// The capabilities its kind requires, in name order.
    pub capabilities: Vec<CapabilityLine>,
}

/// `codebase capabilities --json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields, title = "codebase capabilities --json")]
pub struct CapabilitiesReport {
    /// `codebase-capabilities/1`.
    pub schema: String,
    pub projects: Vec<ProjectLine>,
}

/// Control characters written `\u{..}`: a name from a repository cannot move the cursor.
fn escape(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() {
                format!("\\u{{{:x}}}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect()
}

impl CapabilitiesReport {
    /// A report of `projects`.
    #[must_use]
    pub fn new(projects: Vec<ProjectLine>) -> Self {
        Self {
            schema: REPORT_SCHEMA.to_owned(),
            projects,
        }
    }

    /// The JSON form, with a final newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).map_or_else(|_| String::new(), |text| text + "\n")
    }

    /// One line per required capability per project: `project  capability  engine  decided by
    /// status`, in columns. Projects that require nothing have no line.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut rows: Vec<[String; 5]> = Vec::new();
        for project in &self.projects {
            for line in &project.capabilities {
                let decided = match (&line.decided_by, &line.layer) {
                    (Some(by), Some(layer)) => format!("{by} {}", escape(layer)),
                    (Some(by), None) => by.clone(),
                    (None, _) => "-".to_owned(),
                };
                let mut status = match (line.status, &line.waiver) {
                    (Status::Ok, _) => "ok".to_owned(),
                    (Status::NoEngine, _) => "no engine".to_owned(),
                    (Status::Waived, Some(w)) => format!("waived until {}", w.expires),
                    (Status::Waived, None) => "waived".to_owned(),
                    (Status::EngineDoesNotProvide, _) => "engine does not provide it".to_owned(),
                };
                if let Some(date) = &line.waiver_expired {
                    status.push_str(&format!(" (waiver expired {date})"));
                }
                rows.push([
                    escape(&project.project),
                    escape(&line.capability),
                    line.engine
                        .as_deref()
                        .map_or_else(|| "-".to_owned(), escape),
                    decided,
                    status,
                ]);
            }
        }
        let mut widths = [0usize; 5];
        for row in &rows {
            for (width, cell) in widths.iter_mut().zip(row.iter()) {
                *width = (*width).max(cell.chars().count());
            }
        }
        let mut out = String::new();
        for row in &rows {
            let last = row.len().saturating_sub(1);
            for (index, (cell, width)) in row.iter().zip(widths.iter()).enumerate() {
                if index == last {
                    out.push_str(cell);
                } else {
                    out.push_str(&format!("{cell:<width$}  "));
                }
            }
            out.push('\n');
        }
        out
    }
}

/// The JSON Schema of `codebase capabilities --json`, committed at
/// `schema/codebase-capabilities-1.json`.
#[must_use]
pub fn capabilities_json_schema() -> String {
    let schema = schemars::schema_for!(CapabilitiesReport);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
