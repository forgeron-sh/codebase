//! The error codes of the task plan (MIS-0025), `CBK-0517` onwards, and of `--affected`
//! (MIS-0039), `CBK-0701` onwards, the `07xx` range of `design/10` section 4; and the checks of
//! long-running tasks (MIS-0120), `CBK-0680` to `CBK-0684`. Every code is
//! described once in `docs/plan.md`.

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

/// `ready_when` on a task that is not `persistent = true` (MIS-0120, DEC-0080).
pub const READY_WHEN_NOT_PERSISTENT: &str = "CBK-0680";
/// A `ready_when` with none of `port`, `log`, `http`, or a value out of range.
pub const READY_WHEN_INVALID: &str = "CBK-0681";
/// A task that needs a persistent task which has no `ready_when`.
pub const NEEDS_PERSISTENT_WITHOUT_READY: &str = "CBK-0682";
/// A persistent task with `retries` or `timeout`.
pub const PERSISTENT_WITH_RETRIES_OR_TIMEOUT: &str = "CBK-0683";
/// An interactive task that needs, directly or not, a persistent task.
pub const INTERACTIVE_NEEDS_PERSISTENT: &str = "CBK-0684";

/// `--affected` in a shallow clone that lacks the base revision, or the merge base of the base
/// and `HEAD`.
pub const SHALLOW: &str = "CBK-0701";
/// `--base` names no commit of a repository that is not shallow.
pub const UNKNOWN_BASE: &str = "CBK-0702";
/// The base and `HEAD` have no common ancestor in a repository that is not shallow.
pub const UNRELATED: &str = "CBK-0703";
/// The change cannot be read: `HEAD` points to no commit, or a `git` command fails.
pub const CHANGE_UNREADABLE: &str = "CBK-0704";

/// The `matrix` of a step makes more than 256 instances (MIS-0051, DEC-0058).
pub const MATRIX_TOO_MANY: &str = "CBK-0705";
/// The `project` axis of a `matrix` leaves no instance: no project it selects has a task the
/// targets of the step select.
pub const MATRIX_NO_INSTANCE: &str = "CBK-0706";

/// The engine of a required capability runs with a tool the toolchain does not hold (MIS-0098,
/// `docs/capabilities.md`). The codes of the engines are CBK-0660 to CBK-0669 and are described
/// there, not in `docs/plan.md`: they are not in [`ALL`].
pub const TOOL_NOT_IN_TOOLCHAIN: &str = "CBK-0660";
/// The output of an engine could not be read by the parser its adapter names.
pub const OUTPUT_NOT_PARSED: &str = "CBK-0661";
/// The pattern of a `regex` adapter is not a regex, or lacks a required group.
pub const BAD_PATTERN: &str = "CBK-0662";
/// A command template asks for `{config}` of an engine that renders none (no `[config] render`,
/// or a renderer Codebase does not have), or the path of the rendered file cannot be written into
/// a command safely (MIS-0100).
pub const CONFIG_NOT_RENDERED: &str = "CBK-0663";
/// The code a diagnostic of an engine is printed with, as a finding.
pub const ENGINE_DIAGNOSTIC: &str = "CBK-0664";
/// A setting outside the vocabulary of its capability, or with a value it does not accept
/// (MIS-0100).
pub const SETTING_UNKNOWN: &str = "CBK-0665";
/// A setting of the vocabulary that the renderer of the engine cannot translate (MIS-0100).
pub const SETTING_NOT_TRANSLATED: &str = "CBK-0666";
/// A key of the engine's own config set by two of the settings, `native` and `native_file`
/// (MIS-0100).
pub const SETTING_TWICE: &str = "CBK-0667";
/// A `native_file` that is missing, unreadable, not in the syntax of the engine's config, or
/// outside the repository (MIS-0100).
pub const NATIVE_FILE: &str = "CBK-0668";

/// The codes of `--affected`, in order.
pub const AFFECTED: [&str; 4] = [SHALLOW, UNKNOWN_BASE, UNRELATED, CHANGE_UNREADABLE];

/// Every code of `docs/plan.md`, in order: the plan's, then `--affected`'s.
pub const ALL: [&str; 21] = [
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
    READY_WHEN_NOT_PERSISTENT,
    READY_WHEN_INVALID,
    NEEDS_PERSISTENT_WITHOUT_READY,
    PERSISTENT_WITH_RETRIES_OR_TIMEOUT,
    INTERACTIVE_NEEDS_PERSISTENT,
    SHALLOW,
    UNKNOWN_BASE,
    UNRELATED,
    CHANGE_UNREADABLE,
    MATRIX_TOO_MANY,
    MATRIX_NO_INSTANCE,
];
