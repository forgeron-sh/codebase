//! Schema types, parsing and validation of the repository contract. No I/O.
//!
//! The contract is `codebase.toml` (design/02). This crate takes text and returns typed
//! values or diagnostics; it reads no file, no clock and no environment. Where a date is
//! needed (a waiver that has expired) the caller passes it in.

mod capability;
mod date;
mod diagnostic;
mod glob;
mod locate;
mod merge;
mod parse;
mod render;
mod resolve;
mod schema;
mod suggest;
mod validate;
mod workflow;

pub use capability::{
    CapabilityFile, Certified, ConfigTable, EngineFile, FILE_SCHEMA, FilesMode, Mode, ModeTable,
    PARSERS, PLACEHOLDERS, ResultKind, Scope, Speed, capability_json_schema,
    capability_name_problems, check_engine, engine_json_schema, parse_capability, parse_engine,
    unknown_capability,
};
pub use date::Date;
pub use diagnostic::{Diagnostic, Location, codes};
pub use merge::merge;
pub use render::{
    Entry, RENDERERS, RenderError, Rendering, Translated, render, syntax, tool_files,
};
pub use resolve::{
    CapabilitiesReport, CapabilityLine, CapabilityModel, Level, Levels, ProjectLine, RECOMMENDED,
    REPORT_SCHEMA, Resolution, Say, Status, WaiverInfo, capabilities_json_schema, resolve,
};
pub use schema::{
    Agents, CacheSettings, CapabilityChoice, Ci, Classify, Codeowners, CommitMsg, Contract,
    Delegate, Deps, DepsRule, Ecosystem, EcosystemProjects, Edge, Env, EnvMode, ExactVersions,
    FIXES, FileContains, FileMatches, ForbidsContent, ForbidsPer, HookEntry, HookEvent, HookSpec,
    HookStep, HookTable, Hooks, Kind, LicenceDependencies, LicenceOverride, Licences, MaxSize,
    Network, OnMissing, OneOrMany, PathCheck, Policy, PolicyTools, Prefer, Project,
    ProjectCapability, READY_TIMEOUT_DEFAULT, READY_TIMEOUT_MAX_MS, ReadyProblem, ReadyWhen,
    RequireMention, Resources, Rule, SCOPES, SUPPORTED_SCHEMAS, Scalar, Severity, StagedVariant,
    StepEntry, StepTable, Task, ToolSpec, Toolchain, ToolchainEntry, Waiver, Workflow,
    duration_millis, hook_entries, hook_on_missing, hook_steps,
};
pub use validate::ExtraChecks;
pub use workflow::{
    BUILTIN_PREFIX, BUILTINS, HookProblem, MAX_AXES, MAX_INSTANCES, MAX_VALUES, Step,
    WorkflowProblem, axis_values, builtins_shown, hook_problems, valid_axis_name, valid_axis_value,
    valid_step_id, workflow_problems,
};

/// Parses and validates a contract. Everything that does not need today's date is checked;
/// see [`check`] for the rest (expired waivers, waivers without a `created` date).
///
/// # Errors
///
/// Every problem found, in source order, each with a code, what, why, fix and location.
pub fn parse(source: &str) -> Result<Contract, Vec<Diagnostic>> {
    parse::analyse(source, None, None)
}

/// [`parse`] (with `today` when given, as [`check`] does), and in addition the problems of the
/// workflows that `extra` finds in the contract: the ones that need more than this crate has
/// (the CEL engine for a `when`). They are located and sorted like the contract's own.
///
/// # Errors
///
/// As for [`parse`].
pub fn parse_with(
    source: &str,
    today: Option<Date>,
    extra: &ExtraChecks<'_>,
) -> Result<Contract, Vec<Diagnostic>> {
    parse::analyse(source, today, Some(extra))
}

/// [`parse`], and in addition the checks that need `today`: a waiver whose `expires` is
/// past, and the 90-day limit of a waiver that states no `created` date.
///
/// # Errors
///
/// As for [`parse`].
pub fn check(source: &str, today: Date) -> Result<Contract, Vec<Diagnostic>> {
    parse::analyse(source, Some(today), None)
}

/// The JSON Schema (2020-12) of the contract, generated from the Rust types, with a final
/// newline. It is committed at `schema/codebase-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Contract);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
