//! Schema types, parsing and validation of the repository contract. No I/O.
//!
//! The contract is `codebase.toml` (design/02). This crate takes text and returns typed
//! values or diagnostics; it reads no file, no clock and no environment. Where a date is
//! needed (a waiver that has expired) the caller passes it in.

mod date;
mod diagnostic;
mod glob;
mod locate;
mod merge;
mod parse;
mod schema;
mod suggest;
mod validate;
mod workflow;

pub use date::Date;
pub use diagnostic::{Diagnostic, Location, codes};
pub use merge::merge;
pub use schema::{
    Agents, Ci, Classify, Codeowners, CommitMsg, Contract, Delegate, Deps, DepsRule, Ecosystem,
    EcosystemProjects, Edge, Env, EnvMode, ExactVersions, FileContains, FileMatches, Hooks, Kind,
    LicenceDependencies, LicenceOverride, Licences, Network, OneOrMany, PathCheck, Policy,
    PolicyTools, Project, RequireMention, Resources, Rule, SUPPORTED_SCHEMAS, Scalar, Severity,
    StepEntry, StepTable, Task, ToolSpec, Toolchain, ToolchainEntry, Waiver, Workflow,
};
pub use workflow::{
    BUILTIN_PREFIX, BUILTINS, Step, WorkflowProblem, builtins_shown, valid_step_id,
    workflow_problems,
};

/// Parses and validates a contract. Everything that does not need today's date is checked;
/// see [`check`] for the rest (expired waivers, waivers without a `created` date).
///
/// # Errors
///
/// Every problem found, in source order, each with a code, what, why, fix and location.
pub fn parse(source: &str) -> Result<Contract, Vec<Diagnostic>> {
    parse::analyse(source, None)
}

/// [`parse`], and in addition the checks that need `today`: a waiver whose `expires` is
/// past, and the 90-day limit of a waiver that states no `created` date.
///
/// # Errors
///
/// As for [`parse`].
pub fn check(source: &str, today: Date) -> Result<Contract, Vec<Diagnostic>> {
    parse::analyse(source, Some(today))
}

/// The JSON Schema (2020-12) of the contract, generated from the Rust types, with a final
/// newline. It is committed at `schema/codebase-1.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Contract);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
