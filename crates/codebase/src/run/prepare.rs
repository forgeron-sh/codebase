//! What `codebase run` checks and builds before any process starts: the refusals of this
//! mission (`loose`, a template, shell syntax in `run`), the environment of each
//! task (the allowlist of `exec --strict`, its `pass` and `hashed` names, its environment
//! files), its PATH (the tools of the contract, then the system directories, with the code of
//! `exec`), the program of each command, looked up on that PATH, and the class of each task
//! with the configuration of the classes (`docs/resources.md`). A built-in step of a workflow
//! (`codebase:check`) is this binary, run at the root with the environment Codebase received.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_broker::{BrokerError, ClassName, Config};

use codebase_model::contract::{BUILTIN_PREFIX, Contract, Env, EnvMode};
use codebase_plan::{Command as PlanCommand, Plan, Task as PlanTask};
use codebase_run::{codes, parse_duration, parse_env_file, parse_run};
use codebase_store::{escape_control, exec_codes, home_from_env};
use codebase_tools::{Diagnostic, Platform};

use crate::exec::{
    Environment, System, bin_dirs, child_environment, child_path, env_file_path, find_command,
    has_entry, is_a_path, is_runnable, ordered_tools, path_value, platform_or_fail,
    store_diagnostic, tools_of,
};
use crate::tool_common::{load_contract, load_lock, rendered};
use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT};

/// More than one interactive task is selected (MIS-0123, DEC-0080 section 6). The code is in the
/// range `CBK-0690` to `CBK-0694` of that mission, described in `docs/run.md`.
pub(super) const INTERACTIVE_MANY: &str = "CBK-0690";

/// One process of a task.
pub(super) struct Step {
    pub(super) program: PathBuf,
    pub(super) args: Vec<OsString>,
    /// The `NAME=value` words of the command.
    pub(super) env: Vec<(OsString, OsString)>,
    /// Windows: the text after `cmd`, passed as it is (`cmd` has its own quoting).
    #[cfg_attr(
        not(windows),
        expect(
            dead_code,
            reason = "only `cmd` on Windows takes its command line as it is"
        )
    )]
    pub(super) raw: Option<String>,
}

/// A task ready to run.
pub(super) struct Prepared {
    /// The id, escaped for the terminal.
    pub(super) id: String,
    pub(super) cwd: PathBuf,
    /// The environment of the task; PATH and `GOTOOLCHAIN` are set over it last.
    pub(super) env: Environment,
    /// The processes of a `&&` chain, or the one shell of a `script`.
    pub(super) steps: Vec<Step>,
    /// As the contract writes it, for messages.
    pub(super) timeout: Option<String>,
    /// `resources.class`: the machine-wide class whose slot it holds while it runs.
    pub(super) class: Option<ClassName>,
    /// Whether PATH and `GOTOOLCHAIN` of the run are set over `env`: every task of the
    /// repository; not a built-in step, which runs with Codebase's own environment.
    pub(super) strict: bool,
    /// For a persistent task: what says it is ready (MIS-0122).
    pub(super) service: Option<Service>,
    /// `interactive = true`: the task has the terminal's standard input, output and error
    /// (MIS-0123).
    pub(super) interactive: bool,
}

/// What a service is ready with, and how long it has.
pub(super) struct Service {
    pub(super) spec: super::probe::Spec,
    /// `ready_when.timeout` in milliseconds.
    pub(super) timeout: codebase_run::Millis,
    /// As the contract writes it, or `60s`, for messages.
    pub(super) timeout_text: String,
}

/// The service a persistent task is, with its readiness; `None` for any other task. A service
/// with no `ready_when` is ready as soon as it starts (the spec holds no probe).
fn service_of(task: &PlanTask) -> Option<Service> {
    // An interactive task owns the terminal and runs alone: it is run as one task that lasts
    // until it ends (or Ctrl-C), whether or not it is persistent (MIS-0123); nothing reads its
    // output for a probe, and nothing runs beside it to wait for its readiness.
    if task.persistent != Some(true) || task.interactive == Some(true) {
        return None;
    }
    let ready = task.ready_when.as_ref();
    let text = ready
        .and_then(|r| r.timeout.clone())
        .unwrap_or_else(|| codebase_model::contract::READY_TIMEOUT_DEFAULT.to_owned());
    Some(Service {
        spec: super::probe::Spec {
            port: ready
                .and_then(|r| r.port)
                .and_then(|port| u16::try_from(port).ok()),
            log: ready.and_then(|r| r.log.clone()),
            http: ready.and_then(|r| r.http.clone()),
        },
        timeout: parse_duration(&text).unwrap_or(60_000),
        timeout_text: text,
    })
}

/// The plan error of two interactive tasks or more in one run: one terminal cannot be given to
/// both. `None` when at most one is selected.
fn interactive_many(plan: &Plan) -> Option<Diagnostic> {
    let ids: Vec<&PlanTask> = plan
        .tasks
        .iter()
        .filter(|task| task.interactive == Some(true))
        .collect();
    let (second, names) = (
        ids.get(1)?,
        ids.iter()
            .map(|task| format!("`{}`", shown(task)))
            .collect::<Vec<_>>()
            .join(", "),
    );
    Some(at_field(
        INTERACTIVE_MANY,
        second,
        "interactive",
        format!("{} interactive tasks are selected: {names}", ids.len()),
        "an interactive task owns the terminal's standard input, output and error, so two of them could not share it, and at most one is run at a time",
        "name one of them as the target, or remove `interactive = true` from the others",
    ))
}

/// What the slots of the classes need, when a task names one.
pub(super) struct Broker {
    /// The home of Codebase, whose `locks/slots` holds the slots.
    pub(super) home: PathBuf,
    pub(super) config: Config,
    /// The last component of the repository's directory, for the holder files.
    pub(super) worktree: String,
}

/// What every task shares.
pub(super) struct Ready {
    pub(super) tasks: Vec<Prepared>,
    /// PATH, and `GOTOOLCHAIN=local` when the contract has a `go` entry: set last, so that no
    /// `pass` name, environment file or `NAME=value` word changes them.
    pub(super) forced: Vec<(OsString, OsString)>,
    /// `None` when no task names a class: no slot is taken and the configuration is not read.
    pub(super) broker: Option<Broker>,
    /// The root of the repository: the current directory.
    pub(super) root: PathBuf,
}

/// A diagnostic of a task's field, located where the contract writes it.
fn at_field(
    code: &'static str,
    task: &PlanTask,
    field: &str,
    what: String,
    why: &str,
    fix: &str,
) -> Diagnostic {
    let origin = task
        .provenance
        .get(field)
        .and_then(|origins| origins.first())
        .or_else(|| task.defined.first());
    let (file, line) = origin.map_or_else(
        || ("codebase.toml".to_owned(), None),
        |origin| {
            let file = match &origin.layer {
                Some(layer) => format!("{} (layer {layer})", origin.file),
                None => origin.file.clone(),
            };
            (file, Some(origin.line))
        },
    );
    Diagnostic::new(code, what, why, fix, file, field, line)
}

fn print(diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        crate::print::stderr(&rendered(diagnostic));
    }
    if diagnostics.len() > 1 {
        crate::print::stderr(&format!("error: {} problems\n", diagnostics.len()));
    }
}

fn shown(task: &PlanTask) -> String {
    escape_control(&task.id)
}

/// The refusals of this mission, each task checked, every problem said.
fn refusals(plan: &Plan, contract: &Contract) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if contract
        .env
        .as_ref()
        .is_some_and(|env| env.mode == Some(EnvMode::Loose))
    {
        out.push(Diagnostic::new(
            codes::LOOSE_ENV,
            "`[env] mode = \"loose\"`: `codebase run` runs tasks with a strict environment only",
            "the waiver that must justify a loose environment is not enforced yet, so Codebase does not run loose silently",
            "remove `mode = \"loose\"` and list the variables the tasks need in `pass`",
            "codebase.toml",
            "env.mode",
            None,
        ));
    }
    for task in &plan.tasks {
        let id = shown(task);
        if task
            .env
            .as_ref()
            .is_some_and(|env| env.mode == Some(EnvMode::Loose))
        {
            out.push(at_field(
                codes::LOOSE_ENV,
                task,
                "env",
                format!("`{id}` asks for a loose environment: `codebase run` runs tasks with a strict environment only"),
                "the waiver that must justify a loose environment is not enforced yet, so Codebase does not run loose silently",
                "remove `mode = \"loose\"` and list the variables the task needs in `env.pass`",
            ));
        }
        if let Some(Err(why)) = class_name(task) {
            let class = task
                .resources
                .as_ref()
                .and_then(|r| r.class.as_deref())
                .unwrap_or_default();
            out.push(at_field(
                codebase_broker::codes::CLASS_NAME,
                task,
                "resources",
                format!(
                    "the `resources.class` of `{id}`, `{}`, is not a valid class name: {why}",
                    escape_control(class)
                ),
                "a class names the files of its slots in `$CODEBASE_HOME/locks/slots`, so only a plain name is accepted, never a path",
                "name the class with lower-case ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-`, not a device name of Windows (`con`, `nul`, `com1`...)",
            ));
        }
        let (field, text) = match &task.command {
            PlanCommand::Run(text) => ("run", text),
            PlanCommand::Script(text) => ("script", text),
        };
        if text.contains('\0') {
            out.push(at_field(
                codes::NUL_IN_COMMAND,
                task,
                field,
                format!("the `{field}` of `{id}` holds a NUL character"),
                "no command line can hold a NUL: the task could never start",
                "remove the NUL character from the command",
            ));
        } else if text.contains("{{") {
            out.push(at_field(
                codes::TEMPLATE,
                task,
                field,
                format!("the `{field}` of `{id}` holds a `{{{{ ... }}}}` template, which `codebase run` does not evaluate"),
                "a template would be run as its text",
                "write the value itself in the command",
            ));
        } else if let PlanCommand::Run(text) = &task.command
            && let Err(error) = parse_run(text)
        {
            out.push(at_field(
                codes::RUN_SYNTAX,
                task,
                "run",
                format!("the `run` of `{id}`: {}", escape_control(&error.what)),
                "`run` is split into words and `&&` chains by Codebase, with `'` and `\"` quotes and leading `NAME=value` words: no globbing, no pipe, no redirection, no `$` expansion",
                "use `script` for a shell script (`sh -c` on Unix, `cmd /C` on Windows)",
            ));
        }
    }
    out
}

/// The class of a task, validated; `None` when it names none.
fn class_name(task: &PlanTask) -> Option<Result<ClassName, codebase_broker::InvalidClass>> {
    let class = task.resources.as_ref()?.class.as_deref()?;
    Some(ClassName::new(class))
}

/// A diagnostic of the broker.
pub(super) fn broker_diagnostic(error: &BrokerError) -> Diagnostic {
    Diagnostic::new(
        error.code,
        error.what.clone(),
        error.why,
        error.fix.clone(),
        error.file.clone(),
        error.key.clone(),
        error.line.and_then(|line| u32::try_from(line).ok()),
    )
}

/// The home and the configuration of the classes, when a task of the plan names one.
fn broker(plan: &Plan, root: &Path) -> Result<Option<Broker>, ExitCode> {
    if !plan
        .tasks
        .iter()
        .any(|task| class_name(task).is_some_and(|class| class.is_ok()))
    {
        return Ok(None);
    }
    let home = home_from_env(None).map_err(|e| {
        print(&[store_diagnostic(&e)]);
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let config = Config::load(&home).map_err(|e| {
        print(&[broker_diagnostic(&e)]);
        ExitCode::from(EXIT_CONTRACT)
    })?;
    Ok(Some(Broker {
        home,
        config,
        worktree: codebase_broker::worktree_label(root),
    }))
}

/// The variables of each environment file, by its name in the contract.
type EnvFiles = BTreeMap<String, Vec<(String, String)>>;

/// The variables of every environment file the contract and the tasks name, each read once.
fn env_files(plan: &Plan, contract: &Contract) -> Result<EnvFiles, Vec<Diagnostic>> {
    let mut wanted: Vec<(&str, Option<&PlanTask>)> = Vec::new();
    if let Some(env) = &contract.env {
        wanted.extend(env.files.iter().map(|f| (f.as_str(), None)));
    }
    for task in &plan.tasks {
        if let Some(env) = &task.env {
            wanted.extend(env.files.iter().map(|f| (f.as_str(), Some(task))));
        }
    }
    let mut read = BTreeMap::new();
    let mut problems = Vec::new();
    for (file, task) in wanted {
        if read.contains_key(file) {
            continue;
        }
        let shown_file = escape_control(file);
        let at = |code, what: String, why: &str, fix: &str| match task {
            Some(task) => at_field(code, task, "env", what, why, fix),
            None => Diagnostic::new(code, what, why, fix, "codebase.toml", "env.files", None),
        };
        let text = env_file_path(file)
            .ok_or_else(|| "it is not a relative path inside the repository".to_owned())
            .and_then(|path| fs::read(path).map_err(|error| error.to_string()))
            .and_then(|bytes| {
                String::from_utf8(bytes).map_err(|_| "it is not valid UTF-8".to_owned())
            });
        let text = match text {
            Ok(text) => text,
            Err(why) => {
                problems.push(at(
                    codes::ENV_FILE,
                    format!("the environment file `{shown_file}` cannot be read: {}", escape_control(&why)),
                    "the variables of the files of `env.files` are given to the tasks; a file that does not exist is an error, not an empty environment",
                    "create the file, or remove it from `env.files`",
                ));
                continue;
            }
        };
        match parse_env_file(&text) {
            Ok(pairs) => {
                read.insert(file.to_owned(), pairs);
            }
            Err((line, why)) => problems.push(at(
                codes::ENV_FILE_LINE,
                format!("line {line} of the environment file `{shown_file}` is not `KEY=VALUE`: {why}"),
                "an environment file is `KEY=VALUE` per line and `#` comments, with no quoting rules and no expansion",
                "write the line as `KEY=VALUE`, or start it with `#`",
            )),
        }
    }
    if problems.is_empty() {
        Ok(read)
    } else {
        Err(problems)
    }
}

/// Sets `name` in `env`, over a variable of the same name (without case on Windows).
fn set(env: &mut Environment, name: &str, value: OsString, system: System) {
    env.retain(|(key, _)| !key.to_str().is_some_and(|key| system.same_name(key, name)));
    env.push((name.into(), value));
}

/// The variables `CODEBASE_MATRIX_<AXIS>` of a task instance (axis name in capitals), set on
/// every process of the task after every other source, the `NAME=value` words of a `run`
/// included: no other `CODEBASE_MATRIX_*` reaches the process, whatever set it.
fn with_matrix(steps: &mut [Step], matrix: &BTreeMap<String, String>, system: System) {
    for step in steps {
        step.env.retain(|(key, _)| {
            !key.to_str()
                .is_some_and(|key| crate::exec::is_matrix_name(key, system))
        });
        for (axis, value) in matrix {
            step.env
                .push((crate::exec::matrix_variable(axis).into(), value.into()));
        }
    }
}

/// The environment of a task: the allowlist of `exec --strict`, the `pass` and `hashed` names
/// of `[env]` then of the task, taken from Codebase's environment when they are set, then the
/// variables of the files of `[env]` then of the task.
fn task_environment(
    base: &Environment,
    inherited: &Environment,
    envs: [Option<&Env>; 2],
    files: &EnvFiles,
    system: System,
) -> Environment {
    let mut env = base.clone();
    for (name, value) in crate::exec::declared_values(inherited, &envs, system) {
        set(&mut env, &name, value, system);
    }
    for scope in envs.iter().flatten() {
        for file in &scope.files {
            for (key, value) in files.get(file).into_iter().flatten() {
                set(&mut env, key, value.into(), system);
            }
        }
    }
    env
}

/// The `bin` directories of the tools of the contract, as `exec` finds them; nothing is
/// downloaded. With no tool, no platform and no store are needed.
fn tool_bins(platform: Option<Platform>) -> Result<(Vec<PathBuf>, bool), ExitCode> {
    let loaded = load_contract()?;
    let go = has_entry(&loaded.merged, "go");
    let ordered = ordered_tools(&loaded);
    if ordered.is_empty() {
        return Ok((Vec::new(), go));
    }
    let platform = platform_or_fail(platform)?;
    let locked = load_lock()?.map(|(_, lock)| lock.tools).unwrap_or_default();
    let environment_error = |diagnostics: &[Diagnostic]| {
        print(diagnostics);
        ExitCode::from(EXIT_ENVIRONMENT)
    };
    let tools = tools_of(&ordered, &locked, platform).map_err(|d| {
        print(&d);
        ExitCode::from(crate::tool_common::EXIT_FAILED)
    })?;
    let home = home_from_env(None).map_err(|e| environment_error(&[store_diagnostic(&e)]))?;
    let bins = bin_dirs(&tools, &home, platform).map_err(|d| environment_error(&d))?;
    Ok((bins, go))
}

/// The processes of a task, its program looked up on its PATH; `None` and a diagnostic when a
/// program is not there.
fn steps(
    task: &PlanTask,
    cwd: &Path,
    dirs: &[PathBuf],
    inherited: &Environment,
    path_text: &str,
    system: System,
) -> Result<Vec<Step>, Box<Diagnostic>> {
    let not_found = |program: &str| {
        Box::new(at_field(
            codes::COMMAND_NOT_FOUND,
            task,
            match task.command {
                PlanCommand::Run(_) => "run",
                PlanCommand::Script(_) => "script",
            },
            format!(
                "`{}` of `{}` is not on the PATH of the task: {path_text}",
                escape_control(program),
                shown(task)
            ),
            "the program is looked for in the bin directories of the tools of the contract, then in the system directories",
            "add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine",
        ))
    };
    let find = |program: &str| {
        find_command(program, dirs, inherited, system, &is_runnable)
            .ok_or_else(|| not_found(program))
    };
    match &task.command {
        PlanCommand::Run(text) => {
            let segments = parse_run(text).map_err(|error| {
                Box::new(at_field(
                    codes::RUN_SYNTAX,
                    task,
                    "run",
                    format!(
                        "the `run` of `{}`: {}",
                        shown(task),
                        escape_control(&error.what)
                    ),
                    "`run` is split into words by Codebase, with no shell",
                    "use `script` for a shell script",
                ))
            })?;
            segments
                .into_iter()
                .map(|segment| {
                    let mut argv = segment.argv.into_iter();
                    let program = argv.next().unwrap_or_default();
                    let program = if is_a_path(&program, system) {
                        // Relative to the project; it may be made by a task it needs, so it is
                        // not looked for before the task starts.
                        cwd.join(&program)
                    } else {
                        find(&program)?
                    };
                    Ok(Step {
                        program,
                        args: argv.map(OsString::from).collect(),
                        env: segment
                            .env
                            .into_iter()
                            .map(|(k, v)| (k.into(), v.into()))
                            .collect(),
                        raw: None,
                    })
                })
                .collect()
        }
        PlanCommand::Script(text) => Ok(vec![match system {
            System::Unix => Step {
                program: find("sh")?,
                // `--` ends the options of `sh`: a script starting with `-` is a script.
                args: vec!["-c".into(), "--".into(), text.into()],
                env: Vec::new(),
                raw: None,
            },
            System::Windows => Step {
                program: find("cmd")?,
                args: Vec::new(),
                env: Vec::new(),
                raw: Some(format!("/D /S /C \"{text}\"")),
            },
        }]),
    }
}

/// The process of a built-in step `codebase:<name>`: this binary, `<name>` and no other
/// argument (`codebase:check` is `codebase check`), with no shell.
fn builtin_step(id: &str) -> Result<Step, ExitCode> {
    let name = id.strip_prefix(BUILTIN_PREFIX).unwrap_or(id);
    let program = std::env::current_exe().map_err(|error| {
        crate::print::stderr(&format!(
            "error: the path of this `codebase` binary cannot be read, so `{}` cannot be run: {error}\n",
            escape_control(id)
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    Ok(Step {
        program,
        args: vec![name.into()],
        env: Vec::new(),
        raw: None,
    })
}

/// Every check before a process starts, and the tasks ready to run.
pub(super) fn prepare(
    plan: &Plan,
    contract: &Contract,
    platform: Option<Platform>,
) -> Result<Ready, ExitCode> {
    let refused = refusals(plan, contract);
    if !refused.is_empty() {
        print(&refused);
        return Err(ExitCode::from(EXIT_CONTRACT));
    }
    // A plan problem of `run` as the others (exit 1), said before any task starts.
    if let Some(problem) = interactive_many(plan) {
        print(&[problem]);
        return Err(ExitCode::from(1));
    }
    let files = env_files(plan, contract).map_err(|problems| {
        print(&problems);
        ExitCode::from(EXIT_CONTRACT)
    })?;
    let root = std::env::current_dir().map_err(|error| {
        crate::print::stderr(&format!(
            "error: the current directory cannot be read: {error}\n"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let broker = broker(plan, &root)?;
    let (bins, go) = tool_bins(platform)?;
    let system = System::host();
    let inherited: Environment = std::env::vars_os().collect();
    let path = path_value(&bins, &inherited, true, system).map_err(|dir| {
        print(&[Diagnostic::new(
            exec_codes::COMMAND_NOT_STARTED,
            format!(
                "the PATH of the tasks cannot be built: `{}` holds the separator of PATH",
                escape_control(&dir.to_string_lossy())
            ),
            "PATH is a list of directories separated by one character",
            "move the directory, or the home of the tool store, to a path without it",
            "PATH",
            "",
            None,
        )]);
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let dirs = child_path(&bins, &inherited, true, system);
    let path_text = escape_control(&path.to_string_lossy());
    // The allowlist of `exec --strict`, with PATH and GOTOOLCHAIN as `exec` sets them.
    let base = child_environment(&inherited, path.clone(), true, go, system);
    let mut forced: Vec<(OsString, OsString)> = vec![("PATH".into(), path)];
    if go {
        forced.push(("GOTOOLCHAIN".into(), "local".into()));
    }
    let mut tasks = Vec::new();
    for builtin in &plan.builtins {
        tasks.push(Prepared {
            id: escape_control(&builtin.id),
            // Codebase's own subcommand, not a task of the repository: the environment and
            // PATH this `codebase run` received, as a `codebase check` typed in its place
            // would have (orchestrator decision, 2026-11-30: under the strict PATH, Windows
            // has no `git`).
            env: inherited.clone(),
            cwd: root.clone(),
            steps: vec![builtin_step(&builtin.id)?],
            timeout: None,
            class: None,
            strict: false,
            service: None,
            interactive: false,
        });
    }
    let mut problems = Vec::new();
    for task in &plan.tasks {
        let cwd = root.join(&task.cwd);
        match steps(task, &cwd, &dirs, &inherited, &path_text, system) {
            Ok(mut steps) => {
                with_matrix(&mut steps, &task.matrix, system);
                let mut env = task_environment(
                    &base,
                    &inherited,
                    [contract.env.as_ref(), task.env.as_ref()],
                    &files,
                    system,
                );
                env.retain(|(key, _)| {
                    !key.to_str()
                        .is_some_and(|key| crate::exec::is_matrix_name(key, system))
                });
                tasks.push(Prepared {
                    id: shown(task),
                    env,
                    cwd,
                    steps,
                    timeout: task.timeout.clone(),
                    class: class_name(task).and_then(Result::ok),
                    strict: true,
                    service: service_of(task),
                    interactive: task.interactive == Some(true),
                });
            }
            Err(problem) => problems.push(*problem),
        }
    }
    if !problems.is_empty() {
        print(&problems);
        return Err(ExitCode::from(EXIT_ENVIRONMENT));
    }
    Ok(Ready {
        tasks,
        forced,
        broker,
        root,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_files_are_relative_paths_inside_the_repository() {
        assert_eq!(
            env_file_path(".env.example"),
            Some(PathBuf::from(".env.example"))
        );
        assert_eq!(
            env_file_path("/config/ci.env"),
            Some(PathBuf::from("config/ci.env"))
        );
        assert_eq!(env_file_path("./a.env"), Some(PathBuf::from("./a.env")));
        for refused in ["", "/", "../a.env", "config/../../a.env", "//etc/passwd"] {
            assert_eq!(env_file_path(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_environment_of_a_task_adds_its_names_and_files_to_the_allowlist() {
        let inherited: Environment = [
            ("HOME", "/h"),
            ("SECRET", "s"),
            ("NODE_ENV", "test"),
            ("PASSED", "p"),
        ]
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
        let base = child_environment(&inherited, "/b".into(), true, false, System::Unix);
        let contract_env = Env {
            hashed: vec!["NODE_ENV".into()],
            files: vec!["a.env".into()],
            ..Env::default()
        };
        let task_env = Env {
            pass: vec!["PASSED".into(), "UNSET".into()],
            ..Env::default()
        };
        let mut files = BTreeMap::new();
        files.insert(
            "a.env".to_owned(),
            vec![("FROM_FILE".to_owned(), "1".to_owned())],
        );
        let env = task_environment(
            &base,
            &inherited,
            [Some(&contract_env), Some(&task_env)],
            &files,
            System::Unix,
        );
        let mut names: Vec<String> = env
            .iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["FROM_FILE", "HOME", "NODE_ENV", "PASSED", "PATH"]);
    }
}
