//! The error codes of `codebase run` (MIS-0026), `CBK-0527` onwards. Every code is described
//! once in `docs/run.md`.

/// `[env] mode = "loose"`: `run` does not run a task with the whole environment yet.
pub const LOOSE_ENV: &str = "CBK-0527";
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

/// A glob of `reports` matched no file in an attempt (MIS-0041).
pub const REPORT_NONE: &str = "CBK-0561";
/// A report file cannot be read: an I/O error, a symbolic link, a path out of the project.
pub const REPORT_UNREADABLE: &str = "CBK-0562";
/// A report file is not a JUnit XML report Codebase can read.
pub const REPORT_INVALID: &str = "CBK-0563";
/// A limit of the reports of an attempt is reached: 100 files, 16 MiB a file, 64 MiB in all.
pub const REPORT_LIMIT: &str = "CBK-0564";
/// The file of `--json` cannot be written.
pub const RUN_JSON: &str = "CBK-0565";

/// The codes of the reports and of the run's JSON (MIS-0041), in order. `CBK-0560`, the
/// contract's code for a `reports` entry it refuses, is `codebase_contract`'s.
pub const REPORTS_ALL: [&str; 5] = [
    REPORT_NONE,
    REPORT_UNREADABLE,
    REPORT_INVALID,
    REPORT_LIMIT,
    RUN_JSON,
];

/// Every code of `docs/run.md` from MIS-0026, in order. `CBK-0528` (a persistent task, refused)
/// was removed when `run` learned to run services (MIS-0122): its number is not reused.
pub const ALL: [&str; 8] = [
    LOOSE_ENV,
    TEMPLATE,
    RUN_SYNTAX,
    ENV_FILE,
    ENV_FILE_LINE,
    COMMAND_NOT_FOUND,
    COMMAND_NOT_STARTED,
    NUL_IN_COMMAND,
];

/// A service was not ready within its `ready_when.timeout` (MIS-0122).
pub const NOT_READY: &str = "CBK-0685";
/// A service ended by itself while the run went on (MIS-0122).
pub const SERVICE_ENDED: &str = "CBK-0686";
/// A task needs services and could never get a slot of `--jobs` (MIS-0122).
pub const NO_SLOT: &str = "CBK-0687";

/// The codes of the long-running tasks (MIS-0122, DEC-0080), in order, from `CBK-0685`; the
/// range reserved is `CBK-0685` to `CBK-0689`.
pub const SERVICES_ALL: [&str; 3] = [NOT_READY, SERVICE_ENDED, NO_SLOT];
