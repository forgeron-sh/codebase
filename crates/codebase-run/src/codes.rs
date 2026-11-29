//! The error codes of `codebase run` (MIS-0026), `CBK-0527` onwards. Every code is described
//! once in `docs/run.md`.

/// `[env] mode = "loose"`: `run` does not run a task with the whole environment yet.
pub const LOOSE_ENV: &str = "CBK-0527";
/// `persistent = true`: `run` does not run persistent tasks yet.
pub const PERSISTENT: &str = "CBK-0528";
/// A command holds a `{{ ... }}` template, which `run` does not evaluate.
pub const TEMPLATE: &str = "CBK-0529";
/// A `run` that the shell-less parser refuses: shell syntax, an open quote, an empty command.
pub const RUN_SYNTAX: &str = "CBK-0530";
/// An environment file that cannot be read, or whose path is not inside the repository.
pub const ENV_FILE: &str = "CBK-0531";
/// A line of an environment file that is not `KEY=VALUE`.
pub const ENV_FILE_LINE: &str = "CBK-0532";
/// The program of a task is not on the task's PATH.
pub const COMMAND_NOT_FOUND: &str = "CBK-0533";
/// The program of a task was found and could not be started.
pub const COMMAND_NOT_STARTED: &str = "CBK-0534";
/// A `run` or a `script` holds a NUL character, which no command line can hold.
pub const NUL_IN_COMMAND: &str = "CBK-0535";

/// Every code of `docs/run.md`, in order.
pub const ALL: [&str; 9] = [
    LOOSE_ENV,
    PERSISTENT,
    TEMPLATE,
    RUN_SYNTAX,
    ENV_FILE,
    ENV_FILE_LINE,
    COMMAND_NOT_FOUND,
    COMMAND_NOT_STARTED,
    NUL_IN_COMMAND,
];
