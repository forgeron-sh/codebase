//! The error codes of the task plan (MIS-0025), `CBK-0517` onwards. Every code is described
//! once in `docs/plan.md`.

/// A `needs` entry names a task that the project it points at does not have.
pub const UNKNOWN_TASK: &str = "CBK-0517";
/// A `needs` entry or a target names a project, `project#name`, that is no project.
pub const UNKNOWN_PROJECT: &str = "CBK-0518";
/// The selector of a `needs` entry or of a target, `selector#name`, matches no project.
pub const NO_PROJECT_SELECTED: &str = "CBK-0519";
/// A `needs` entry, a target or a `for` selector cannot be read.
pub const INVALID_REFERENCE: &str = "CBK-0520";
/// Tasks need each other in a cycle.
pub const CYCLE: &str = "CBK-0521";
/// A target selects no task.
pub const EMPTY_TARGET: &str = "CBK-0522";
/// A resolved task has neither `run` nor `script`, or both.
pub const COMMAND: &str = "CBK-0523";
/// A `[project."x".tasks.<name>]` whose key matches no project.
pub const ORPHAN_OVERRIDE: &str = "CBK-0524";
/// Two `[project."x".tasks.<name>]` tables apply to the same task of one project.
pub const OVERLAPPING_OVERRIDES: &str = "CBK-0525";
/// `for` in a `[project."x".tasks.<name>]` table.
pub const FOR_IN_PROJECT: &str = "CBK-0526";

/// Every code of `docs/plan.md`, in order.
pub const ALL: [&str; 10] = [
    UNKNOWN_TASK,
    UNKNOWN_PROJECT,
    NO_PROJECT_SELECTED,
    INVALID_REFERENCE,
    CYCLE,
    EMPTY_TARGET,
    COMMAND,
    ORPHAN_OVERRIDE,
    OVERLAPPING_OVERRIDES,
    FOR_IN_PROJECT,
];
