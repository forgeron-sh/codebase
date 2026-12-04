//! `codebase exec [--strict] [--platform <id>] -- <command> [args...]` (design/05 section 6,
//! DEC-0020, MIS-0023): runs a command with the tools of the contract first on its PATH, built
//! by Codebase. `--print-identity` prints the toolchain identity instead and runs nothing.
//!
//! The tools are those of `[toolchain.tools]`, found in the store with `codebase_store::locate`
//! for the platform, and checked against their lock entry: nothing is downloaded or installed.
//! This module is the only place of the product that runs a program the user names; the PATH,
//! the environment and the lookup of the command are pure functions of values, so that the
//! rules of each system are tested on any of them.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::Contract;
use codebase_rules::delegate::WINDOWS_SYSTEM_VARIABLES;
use codebase_store::{
    StoreError, codes as store_codes, escape_control, exec_codes, home_from_env, installed_archive,
    locate,
};
use codebase_tools::{Diagnostic, LOCK_FILE, LockedPlatform, LockedTool, Platform};
use toml::de::DeTable;

use crate::tool_check::contract_tools;
use crate::tool_common::{
    EXIT_FAILED, Loaded, Read, exit_of, load_contract, load_lock, problem, read_manifest, report,
};
use crate::workspace::EXIT_ENVIRONMENT;

/// What the command line asked for.
pub(crate) struct Options {
    pub(crate) strict: bool,
    pub(crate) platform: Option<Platform>,
    /// Print the toolchain identity and run nothing.
    pub(crate) print_identity: bool,
    /// The command and its arguments.
    pub(crate) command: Vec<OsString>,
}

/// The rules of PATH and of the environment of a system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Unix,
    Windows,
}

impl System {
    /// The system this binary runs on.
    pub(crate) const fn host() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    const fn separator(self) -> char {
        match self {
            Self::Unix => ':',
            Self::Windows => ';',
        }
    }

    /// Variable names have no case on Windows.
    pub(crate) fn same_name(self, a: &str, b: &str) -> bool {
        match self {
            Self::Unix => a == b,
            Self::Windows => a.eq_ignore_ascii_case(b),
        }
    }
}

/// The variables the environment of `--strict` keeps, besides those starting with
/// [`KEPT_PREFIX`] (`docs/exec.md`). The same list on every system; Windows also keeps
/// [`WINDOWS_SYSTEM_VARIABLES`], what it needs to start a program.
pub(crate) const KEPT: [&str; 15] = [
    "HOME",
    "USERPROFILE",
    "TMPDIR",
    "TEMP",
    "LANG",
    "TERM",
    "CI",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "all_proxy",
];

/// The prefix of the variables of Codebase, which `--strict` keeps.
pub(crate) const KEPT_PREFIX: &str = "CODEBASE_";

/// The prefix of the variables Codebase sets for the axes of a matrix (`CODEBASE_MATRIX_<AXIS>`,
/// MIS-0051). Those of Codebase's own environment reach no task: `--strict` does not keep them,
/// and a `pass` does not take them; only the plan sets them, after every other source.
pub(crate) const MATRIX_PREFIX: &str = "CODEBASE_MATRIX_";

/// True when `name` is of [`MATRIX_PREFIX`] (case ignored on Windows).
pub(crate) fn is_matrix_name(name: &str, system: System) -> bool {
    match system {
        System::Unix => name.starts_with(MATRIX_PREFIX),
        System::Windows => name
            .get(..MATRIX_PREFIX.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(MATRIX_PREFIX)),
    }
}

/// The variables the `pass` and `hashed` lists of `scopes` name that are set in `inherited`, in
/// order of the lists: the one function that reads what `[env]` declares, for the environment of
/// a task and for the `env` a `when` sees. A name of [`MATRIX_PREFIX`] is never one of them.
pub(crate) fn declared_values(
    inherited: &Environment,
    scopes: &[Option<&codebase_model::contract::Env>],
    system: System,
) -> Vec<(String, OsString)> {
    let mut out = Vec::new();
    for scope in scopes.iter().flatten() {
        for name in scope.pass.iter().chain(&scope.hashed) {
            if is_matrix_name(name, system) {
                continue;
            }
            if let Some(value) = lookup(inherited, name, system) {
                out.push((name.clone(), value.clone()));
            }
        }
    }
    out
}

/// The variable `CODEBASE_MATRIX_<AXIS>` Codebase sets for the axis `axis` of a task instance.
pub(crate) fn matrix_variable(axis: &str) -> String {
    format!("{MATRIX_PREFIX}{}", axis.to_ascii_uppercase())
}

/// The `hashed` names of `scopes` (`[env]`, then the task's), each once, sorted, with the value
/// the task would see: read from `inherited` as [`declared_values`] reads it, `None` when the
/// name is not set (which is not an empty value). A name of [`MATRIX_PREFIX`] is never one.
pub(crate) fn hashed_values(
    inherited: &Environment,
    scopes: &[Option<&codebase_model::contract::Env>],
    system: System,
) -> Vec<(String, Option<OsString>)> {
    let mut names: Vec<&String> = scopes
        .iter()
        .flatten()
        .flat_map(|scope| scope.hashed.iter())
        .filter(|name| !is_matrix_name(name, system))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| (name.clone(), lookup(inherited, name, system).cloned()))
        .collect()
}

/// The `pass` names of `scopes`, each once, sorted: those that are not also `hashed` (a variable
/// both passed and hashed is hashed, DEC-0062 3) and not of [`MATRIX_PREFIX`].
pub(crate) fn passed_names(
    scopes: &[Option<&codebase_model::contract::Env>],
    system: System,
) -> Vec<String> {
    let hashed: Vec<&String> = scopes
        .iter()
        .flatten()
        .flat_map(|scope| scope.hashed.iter())
        .collect();
    let mut names: Vec<String> = scopes
        .iter()
        .flatten()
        .flat_map(|scope| scope.pass.iter())
        .filter(|name| !is_matrix_name(name, system) && !hashed.contains(name))
        .cloned()
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The relative path of an environment file inside the repository: `/` is the root, `..` and
/// absolute paths are refused.
pub(crate) fn env_file_path(file: &str) -> Option<PathBuf> {
    let relative = file.strip_prefix('/').unwrap_or(file);
    let path = Path::new(relative);
    let inside = !relative.is_empty()
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
    inside.then(|| path.to_path_buf())
}

/// The system directories `--strict` puts after the tools on Unix.
pub(crate) const UNIX_SYSTEM_DIRS: [&str; 2] = ["/usr/bin", "/bin"];

/// The environment of the process as values: name and value, in the order the system gave them.
pub(crate) type Environment = Vec<(OsString, OsString)>;

/// The value of `name` in `environment`, with the case of the name ignored on Windows.
pub(crate) fn lookup<'a>(
    environment: &'a Environment,
    name: &str,
    system: System,
) -> Option<&'a OsString> {
    environment
        .iter()
        .find(|(key, _)| key.to_str().is_some_and(|key| system.same_name(key, name)))
        .map(|(_, value)| value)
}

/// True when `--strict` keeps the variable `name`: a name of [`KEPT`], of [`KEPT_PREFIX`], or
/// on Windows of [`WINDOWS_SYSTEM_VARIABLES`].
pub(crate) fn is_kept(name: &str, system: System) -> bool {
    let prefixed = !is_matrix_name(name, system)
        && match system {
            System::Unix => name.starts_with(KEPT_PREFIX),
            System::Windows => name
                .get(..KEPT_PREFIX.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(KEPT_PREFIX)),
        };
    let windows = system == System::Windows
        && WINDOWS_SYSTEM_VARIABLES
            .iter()
            .any(|kept| system.same_name(kept, name));
    prefixed || windows || KEPT.iter().any(|kept| system.same_name(kept, name))
}

/// The system directories of `--strict`: `/usr/bin` and `/bin` on Unix, the `System32`
/// directory of `SystemRoot` on Windows (none when `SystemRoot` is not set).
pub(crate) fn system_dirs(environment: &Environment, system: System) -> Vec<PathBuf> {
    match system {
        System::Unix => UNIX_SYSTEM_DIRS.iter().map(PathBuf::from).collect(),
        System::Windows => lookup(environment, "SystemRoot", system)
            .filter(|root| !root.is_empty())
            .map(|root| {
                let mut dir = root.clone();
                dir.push("\\System32");
                vec![PathBuf::from(dir)]
            })
            .unwrap_or_default(),
    }
}

/// The directories of a PATH value, empty entries left out.
pub(crate) fn split_path(value: &OsStr, system: System) -> Vec<PathBuf> {
    value
        .to_string_lossy()
        .split(system.separator())
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The directories of the child's PATH: the `bin` directories of the tools, then the inherited
/// PATH, or with `strict` the system directories.
pub(crate) fn child_path(
    bins: &[PathBuf],
    environment: &Environment,
    strict: bool,
    system: System,
) -> Vec<PathBuf> {
    let mut dirs = bins.to_vec();
    if strict {
        dirs.extend(system_dirs(environment, system));
    } else if let Some(inherited) = lookup(environment, "PATH", system) {
        dirs.extend(split_path(inherited, system));
    }
    dirs
}

/// The PATH value of the child: the `bin` directories of the tools, then the inherited PATH
/// as it is written (empty entries included), or with `strict` the system directories. A
/// directory of the store or of the system that holds the separator is returned as the error.
pub(crate) fn path_value(
    bins: &[PathBuf],
    environment: &Environment,
    strict: bool,
    system: System,
) -> Result<OsString, PathBuf> {
    let mut own = bins.to_vec();
    if strict {
        own.extend(system_dirs(environment, system));
    }
    let mut value = join_path(&own, system)?;
    if !strict
        && let Some(inherited) = lookup(environment, "PATH", system)
        && !inherited.is_empty()
    {
        if !value.is_empty() {
            value.push(system.separator().to_string());
        }
        value.push(inherited);
    }
    Ok(value)
}

/// The PATH value of `dirs`, or the first directory that holds the separator and cannot be in
/// one.
pub(crate) fn join_path(dirs: &[PathBuf], system: System) -> Result<OsString, PathBuf> {
    let mut out = OsString::new();
    for (index, dir) in dirs.iter().enumerate() {
        let text = dir.as_os_str();
        if text.to_string_lossy().contains(system.separator())
            || (system == System::Windows && text.to_string_lossy().contains('"'))
        {
            return Err(dir.clone());
        }
        if index > 0 {
            out.push(system.separator().to_string());
        }
        out.push(text);
    }
    Ok(out)
}

/// The environment of the child: the inherited one, or with `strict` the variables of the
/// allowlist only; then `PATH`, and `GOTOOLCHAIN=local` when the contract has a `go` entry.
pub(crate) fn child_environment(
    environment: &Environment,
    path: OsString,
    strict: bool,
    go: bool,
    system: System,
) -> Environment {
    let replaced = |name: &str| {
        system.same_name(name, "PATH") || (go && system.same_name(name, "GOTOOLCHAIN"))
    };
    let mut out: Environment = environment
        .iter()
        .filter(|(key, _)| {
            let Some(key) = key.to_str() else {
                // A name that is not UTF-8 is none of the allowlist.
                return !strict;
            };
            !replaced(key) && (!strict || is_kept(key, system))
        })
        .cloned()
        .collect();
    out.push(("PATH".into(), path));
    if go {
        out.push(("GOTOOLCHAIN".into(), "local".into()));
    }
    out
}

/// The extensions a command name is tried with on Windows: those of `PATHEXT`, the bare name
/// first only when it already ends with one of them.
fn extensions(program: &str, environment: &Environment, system: System) -> Vec<String> {
    match system {
        System::Unix => vec![String::new()],
        System::Windows => {
            let list = lookup(environment, "PATHEXT", system).map_or_else(
                || ".COM;.EXE;.BAT;.CMD".to_owned(),
                |value| value.to_string_lossy().into_owned(),
            );
            let known: Vec<String> = list
                .split(';')
                .filter(|e| !e.is_empty())
                .map(str::to_owned)
                .collect();
            let lower = program.to_ascii_lowercase();
            let mut all = Vec::new();
            if known
                .iter()
                .any(|e| lower.ends_with(&e.to_ascii_lowercase()))
            {
                all.push(String::new());
            }
            all.extend(known);
            all
        }
    }
}

/// True when `program` is a path (it holds a separator) rather than a name to look up.
pub(crate) fn is_a_path(program: &str, system: System) -> bool {
    match system {
        System::Unix => program.contains('/'),
        System::Windows => program.contains(['/', '\\']),
    }
}

/// The candidates for `program`, in the order they are tried: a path as it is, or the name in
/// each directory of `dirs`, with the extensions of the system. `runnable` says whether a
/// candidate is a program that can be run.
pub(crate) fn find_command(
    program: &str,
    dirs: &[PathBuf],
    environment: &Environment,
    system: System,
    runnable: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if is_a_path(program, system) {
        return Some(PathBuf::from(program));
    }
    let extensions = extensions(program, environment, system);
    dirs.iter().find_map(|dir| {
        extensions.iter().find_map(|extension| {
            let path = dir.join(format!("{program}{extension}"));
            runnable(&path).then_some(path)
        })
    })
}

/// True when `path` is a file this system can run: a regular file with an execute bit on Unix,
/// a regular file elsewhere.
pub(crate) fn is_runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        fs::metadata(path).is_ok_and(|meta| meta.is_file())
    }
}

/// True when the contract has an entry `name`: `[toolchain] <name>` (rust, go, bun, node,
/// python), or a tool of `[toolchain.tools]` of that name.
pub(crate) fn has_entry(contract: &Contract, name: &str) -> bool {
    contract.toolchain.as_ref().is_some_and(|toolchain| {
        let named = match name {
            "rust" => toolchain.rust.is_some(),
            "go" => toolchain.go.is_some(),
            "bun" => toolchain.bun.is_some(),
            "node" => toolchain.node.is_some(),
            "python" => toolchain.python.is_some(),
            _ => false,
        };
        named || toolchain.tools.contains_key(name)
    })
}

/// The tools of `[toolchain.tools]` with their exact version, in the order of the contract:
/// those `codebase.toml` writes, in its order, then those only a layer pins, by name.
pub(crate) fn ordered_tools(loaded: &Loaded) -> Vec<(String, String)> {
    let mut wanted = contract_tools(&loaded.merged);
    let mut out = Vec::new();
    for name in written_order(&loaded.text) {
        if let Some(version) = wanted.remove(&name) {
            out.push((name, version));
        }
    }
    out.extend(wanted);
    out
}

/// The names of `[toolchain.tools]` in the order `codebase.toml` writes them.
fn written_order(text: &str) -> Vec<String> {
    let Ok(root) = DeTable::parse(text) else {
        return Vec::new();
    };
    let Some(tools) =
        table_in(root.get_ref(), "toolchain").and_then(|toolchain| table_in(toolchain, "tools"))
    else {
        return Vec::new();
    };
    let mut keys: Vec<(usize, String)> = tools
        .iter()
        .map(|(key, _)| (key.span().start, key.get_ref().as_ref().to_owned()))
        .collect();
    keys.sort();
    keys.into_iter().map(|(_, name)| name).collect()
}

fn table_in<'a, 'b>(table: &'a DeTable<'b>, name: &str) -> Option<&'a DeTable<'b>> {
    table
        .iter()
        .find(|(key, _)| key.get_ref().as_ref() == name)
        .and_then(|(_, value)| value.get_ref().as_table())
}

/// A tool of the contract as the store and the lock have it for one platform.
pub(crate) struct Tool {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) read: Read,
    /// The lock entry of the platform, when the lock has one at the contract's version.
    pub(crate) entry: Option<LockedPlatform>,
}

/// The tools of the contract, with their manifest and lock entry; a manifest that cannot be
/// read is a diagnostic.
pub(crate) fn tools_of(
    ordered: &[(String, String)],
    locked: &[LockedTool],
    platform: Platform,
) -> Result<Vec<Tool>, Vec<Diagnostic>> {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for (name, version) in ordered {
        match read_manifest(name) {
            Ok(read) => out.push(Tool {
                name: name.clone(),
                version: version.clone(),
                read,
                entry: lock_entry(locked, name, version, platform),
            }),
            Err(diagnostics) => problems.extend(diagnostics),
        }
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

fn lock_entry(
    locked: &[LockedTool],
    name: &str,
    version: &str,
    platform: Platform,
) -> Option<LockedPlatform> {
    locked
        .iter()
        .find(|tool| tool.name == name && tool.version == version)
        .and_then(|tool| tool.platform(platform.id()))
        .cloned()
}

/// The store path of a tree, for messages: relative to the home.
fn tree_name(name: &str, version: &str, platform: Platform) -> String {
    format!("tools/{name}/{version}/{}", platform.id())
}

/// The diagnostic of a tool that is not installed for the platform.
pub(crate) fn not_installed(tool: &Tool, platform: Platform) -> Diagnostic {
    problem(
        store_codes::NOT_INSTALLED,
        format!(
            "`{}` {} is not installed for `{}`",
            tool.name,
            tool.version,
            platform.id()
        ),
        "`codebase exec` runs the tools of the store and installs nothing",
        "run `codebase setup`",
        &tree_name(&tool.name, &tool.version, platform),
        &tool.name,
    )
}

/// The diagnostic of a tree that is not the archive of the lock, or of a tool the lock has no
/// entry of.
pub(crate) fn not_locked(tool: &Tool, platform: Platform, found: &str) -> Diagnostic {
    let id = platform.id();
    let what = match &tool.entry {
        Some(entry) => format!(
            "the tree of `{}` {} for `{id}` is from the archive {found}, the lock says {}",
            tool.name, tool.version, entry.sha256
        ),
        None => format!(
            "the lock has no entry of `{}` at `{}` for `{id}` to check its tree against",
            tool.name, tool.version
        ),
    };
    problem(
        exec_codes::TREE_NOT_LOCKED,
        what,
        "the tools on PATH are those of the lock: the marker of a tree holds the SHA-256 of its archive",
        "run `codebase setup`, which installs the archive of the lock",
        &tree_name(&tool.name, &tool.version, platform),
        &tool.name,
    )
}

/// The `bin` directories of the tools, in order, each once; or what is wrong with each tool
/// that cannot be run.
pub(crate) fn bin_dirs(
    tools: &[Tool],
    home: &Path,
    platform: Platform,
) -> Result<Vec<PathBuf>, Vec<Diagnostic>> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut problems = Vec::new();
    for tool in tools {
        let bins = match locate(
            home,
            &tool.name,
            &tool.version,
            platform,
            &tool.read.manifest,
        ) {
            Ok(bins) => bins,
            Err(error) if error.code() == store_codes::NOT_INSTALLED => {
                problems.push(not_installed(tool, platform));
                continue;
            }
            Err(error) => {
                problems.push(store_diagnostic(&error));
                continue;
            }
        };
        let found = match installed_archive(home, &tool.name, &tool.version, platform) {
            Ok(found) => found.unwrap_or_default(),
            Err(error) => {
                problems.push(store_diagnostic(&error));
                continue;
            }
        };
        if tool
            .entry
            .as_ref()
            .is_none_or(|entry| entry.sha256 != found)
        {
            problems.push(not_locked(tool, platform, &found));
            continue;
        }
        for bin in bins {
            if let Some(dir) = bin.path.parent()
                && !dirs.iter().any(|known| known == dir)
            {
                dirs.push(dir.to_path_buf());
            }
        }
    }
    if problems.is_empty() {
        Ok(dirs)
    } else {
        Err(problems)
    }
}

pub(crate) fn store_diagnostic(error: &StoreError) -> Diagnostic {
    error.diagnostic().clone()
}

/// The exit status of an error of `exec`: the environment (4) for a tool the store lacks and a
/// command that cannot be found or started, as `exit_of` says for the others.
fn exit_status(code: &str) -> u8 {
    let environment = [
        store_codes::NOT_INSTALLED,
        exec_codes::TREE_NOT_LOCKED,
        exec_codes::COMMAND_NOT_FOUND,
        exec_codes::COMMAND_NOT_STARTED,
    ];
    if environment.contains(&code) {
        EXIT_ENVIRONMENT
    } else {
        exit_of(code)
    }
}

pub(crate) fn fail(diagnostics: &[Diagnostic]) -> ExitCode {
    report(diagnostics);
    ExitCode::from(
        diagnostics
            .first()
            .map_or(EXIT_FAILED, |first| exit_status(first.code)),
    )
}

/// The platform asked, or the machine's.
pub(crate) fn platform_or_fail(asked: Option<Platform>) -> Result<Platform, ExitCode> {
    asked.or_else(Platform::current).ok_or_else(|| {
        fail(&[problem(
            store_codes::UNKNOWN_PLATFORM,
            format!(
                "this machine ({} {}) is not one of the platforms of the tools",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            "a tool is found in the store by the platform of its artifact",
            "pass `--platform <id>` with the platform whose artifacts run here",
            LOCK_FILE,
            "",
        )])
    })
}

/// `codebase exec`.
pub(crate) fn run(options: &Options) -> ExitCode {
    match exec(options) {
        Ok(code) | Err(code) => code,
    }
}

fn exec(options: &Options) -> Result<ExitCode, ExitCode> {
    let loaded = load_contract()?;
    let platform = platform_or_fail(options.platform)?;
    let locked = load_lock()?.map(|(_, lock)| lock.tools).unwrap_or_default();
    let ordered = ordered_tools(&loaded);
    let tools = tools_of(&ordered, &locked, platform).map_err(|d| fail(&d))?;
    let home = home_from_env(None).map_err(|error| fail(&[store_diagnostic(&error)]))?;
    let bins = bin_dirs(&tools, &home, platform).map_err(|d| fail(&d))?;
    if options.print_identity {
        return crate::identity::print(&loaded, &tools, &home, platform).map_err(|d| fail(&d));
    }

    let system = System::host();
    let environment: Environment = std::env::vars_os().collect();
    let dirs = child_path(&bins, &environment, options.strict, system);
    let path = path_value(&bins, &environment, options.strict, system).map_err(|dir| {
        fail(&[problem(
            exec_codes::COMMAND_NOT_STARTED,
            format!(
                "the PATH of the command cannot be built: `{}` holds the separator of PATH",
                escape_control(&dir.to_string_lossy())
            ),
            "PATH is a list of directories separated by one character",
            "move the directory, or the home of the tool store, to a path without it",
            "PATH",
            "",
        )])
    })?;
    let Some((program, args)) = options.command.split_first() else {
        return Err(ExitCode::from(EXIT_FAILED));
    };
    let name = program.to_string_lossy().into_owned();
    let shown_path = escape_control(&path.to_string_lossy());
    let Some(found) = find_command(&name, &dirs, &environment, system, &is_runnable) else {
        return Err(fail(&[problem(
            exec_codes::COMMAND_NOT_FOUND,
            format!(
                "`{}` is not on the PATH of the command: {shown_path}",
                escape_control(&name)
            ),
            "the command is looked for in the bin directories of the tools of the contract, then in the inherited PATH (with `--strict`, the system directories)",
            "add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine",
            "PATH",
            "",
        )]));
    };
    let go = has_entry(&loaded.merged, "go");
    let child = child_environment(&environment, path, options.strict, go, system);
    let status = std::process::Command::new(&found)
        .args(args)
        .env_clear()
        .envs(child)
        .status();
    let status = match status {
        Ok(status) => status,
        Err(error) => {
            let (code, what) = if error.kind() == std::io::ErrorKind::NotFound {
                (
                    exec_codes::COMMAND_NOT_FOUND,
                    format!(
                        "`{}` is not on the PATH of the command: {shown_path}",
                        escape_control(&name)
                    ),
                )
            } else {
                (
                    exec_codes::COMMAND_NOT_STARTED,
                    format!("`{}` could not be started: {error}", escape_control(&name)),
                )
            };
            return Err(fail(&[problem(
                code,
                what,
                "the command is run directly, with no shell",
                "check that the file is a program of this system and that it may be run",
                "PATH",
                "",
            )]));
        }
    };
    match status.code() {
        Some(code) => Ok(exit_with(code)),
        None => Err(fail(&[problem(
            exec_codes::SIGNAL,
            format!(
                "`{}` was stopped by a signal{}",
                escape_control(&name),
                signal_of(&status)
            ),
            "the command did not exit: the system stopped it",
            "see what stopped it; run it again",
            "",
            "",
        )])),
    }
}

/// The exit status of the command as the exit status of `codebase`; a status that does not fit
/// in one byte (Windows) leaves the process with it at once.
fn exit_with(code: i32) -> ExitCode {
    match u8::try_from(code) {
        Ok(byte) => ExitCode::from(byte),
        Err(_) => std::process::exit(code),
    }
}

#[cfg(unix)]
fn signal_of(status: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    status
        .signal()
        .map_or_else(String::new, |signal| format!(" ({signal})"))
}

#[cfg(not(unix))]
fn signal_of(_status: &std::process::ExitStatus) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Environment {
        pairs
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }

    fn names(environment: &Environment) -> Vec<String> {
        let mut out: Vec<String> = environment
            .iter()
            .map(|(key, _)| key.to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn strict_keeps_the_allowlist_and_sets_path_and_gotoolchain() {
        let inherited = env(&[
            ("HOME", "/h"),
            ("LANG", "C"),
            ("PATH", "/x"),
            ("CODEBASE_HOME", "/s"),
            ("SECRET", "no"),
            ("RUSTUP_TOOLCHAIN", "nightly"),
            ("https_proxy", "http://p"),
            ("GOTOOLCHAIN", "auto"),
        ]);
        let child = child_environment(&inherited, "/b".into(), true, true, System::Unix);
        assert_eq!(
            names(&child),
            [
                "CODEBASE_HOME",
                "GOTOOLCHAIN",
                "HOME",
                "LANG",
                "PATH",
                "https_proxy"
            ]
        );
        assert_eq!(
            lookup(&child, "GOTOOLCHAIN", System::Unix),
            Some(&OsString::from("local"))
        );
        assert_eq!(
            lookup(&child, "PATH", System::Unix),
            Some(&OsString::from("/b"))
        );
        // Without `go`, GOTOOLCHAIN is neither added nor kept by `--strict`.
        let child = child_environment(&inherited, "/b".into(), true, false, System::Unix);
        assert!(lookup(&child, "GOTOOLCHAIN", System::Unix).is_none());
        // Not strict: everything is inherited, PATH replaced, nothing else added.
        let child = child_environment(&inherited, "/b".into(), false, false, System::Unix);
        assert_eq!(child.len(), inherited.len());
        assert_eq!(
            lookup(&child, "RUSTUP_TOOLCHAIN", System::Unix),
            Some(&OsString::from("nightly"))
        );
    }

    #[test]
    fn on_windows_names_have_no_case_and_system32_comes_from_systemroot() {
        let inherited = env(&[
            ("Path", "C:\\x"),
            ("SystemRoot", "D:\\Win"),
            ("UserProfile", "C:\\u"),
            ("codebase_home", "C:\\s"),
            ("Temp", "C:\\t"),
            ("windir", "D:\\Win"),
        ]);
        assert_eq!(
            system_dirs(&inherited, System::Windows),
            [PathBuf::from("D:\\Win\\System32")]
        );
        assert!(system_dirs(&env(&[]), System::Windows).is_empty());
        let dirs = child_path(&[PathBuf::from("C:\\b")], &inherited, true, System::Windows);
        assert_eq!(
            join_path(&dirs, System::Windows),
            Ok(OsString::from("C:\\b;D:\\Win\\System32"))
        );
        let child = child_environment(&inherited, "C:\\b".into(), true, false, System::Windows);
        assert_eq!(
            names(&child),
            [
                "PATH",
                "SystemRoot",
                "Temp",
                "UserProfile",
                "codebase_home",
                "windir"
            ]
        );
        let loose = child_path(
            &[PathBuf::from("C:\\b")],
            &inherited,
            false,
            System::Windows,
        );
        assert_eq!(loose, [PathBuf::from("C:\\b"), PathBuf::from("C:\\x")]);
        // The inherited PATH is kept as it is written, its empty entries too.
        let mut trailing = inherited.clone();
        trailing.retain(|(key, _)| key != "Path");
        trailing.push(("Path".into(), "C:\\x;;C:\\y;".into()));
        assert_eq!(
            path_value(&[PathBuf::from("C:\\b")], &trailing, false, System::Windows),
            Ok(OsString::from("C:\\b;C:\\x;;C:\\y;"))
        );
        assert_eq!(
            path_value(&[PathBuf::from("C:\\b")], &trailing, true, System::Windows),
            Ok(OsString::from("C:\\b;D:\\Win\\System32"))
        );
    }

    /// The Windows names of `docs/exec.md` (MIS-0030), kept besides the allowlist on Windows.
    const WINDOWS_NAMES: [&str; 5] = ["SystemRoot", "WINDIR", "PATHEXT", "TEMP", "TMP"];

    #[test]
    fn strict_keeps_the_windows_names_on_windows_only_and_nothing_else() {
        for name in WINDOWS_NAMES {
            assert!(is_kept(name, System::Windows), "{name}");
            assert!(
                is_kept(&name.to_ascii_lowercase(), System::Windows),
                "{name} without case"
            );
        }
        // On Unix the strict environment is what it was: of these names, only TEMP.
        for name in WINDOWS_NAMES {
            assert_eq!(is_kept(name, System::Unix), KEPT.contains(&name), "{name}");
        }
        for name in [
            "ComSpec",
            "APPDATA",
            "LOCALAPPDATA",
            "CANARY_OF_THE_TEST",
            "GITHUB_TOKEN",
            "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS",
            "SystemRootX",
            "XWINDIR",
        ] {
            assert!(!is_kept(name, System::Windows), "{name}");
            assert!(!is_kept(name, System::Unix), "{name}");
        }
        let inherited = env(&[
            ("SystemRoot", "D:\\Win"),
            ("windir", "D:\\Win"),
            ("PathExt", ".EXE;.CMD"),
            ("TMP", "C:\\t"),
            ("CANARY_OF_THE_TEST", "no"),
        ]);
        let windows = child_environment(&inherited, "C:\\b".into(), true, false, System::Windows);
        assert_eq!(
            names(&windows),
            ["PATH", "PathExt", "SystemRoot", "TMP", "windir"]
        );
        assert_eq!(
            lookup(&windows, "SYSTEMROOT", System::Windows),
            Some(&OsString::from("D:\\Win"))
        );
        let unix = child_environment(&inherited, "/b".into(), true, false, System::Unix);
        assert_eq!(names(&unix), ["PATH"]);
    }

    #[test]
    fn a_directory_with_the_separator_cannot_be_on_path() {
        let dirs = [PathBuf::from("/a:b")];
        assert_eq!(join_path(&dirs, System::Unix), Err(PathBuf::from("/a:b")));
        assert!(join_path(&dirs, System::Windows).is_ok());
    }

    #[test]
    fn a_command_is_looked_up_with_the_rules_of_each_system() {
        let dirs = [PathBuf::from("/one"), PathBuf::from("/two")];
        let exists = |wanted: &'static [&'static str]| {
            move |path: &Path| wanted.iter().any(|w| Path::new(w) == path)
        };
        let unix = exists(&["/two/acme", "/one/acme.exe"]);
        assert_eq!(
            find_command("acme", &dirs, &env(&[]), System::Unix, &unix),
            Some(PathBuf::from("/two/acme"))
        );
        // On Windows a bare name takes the extensions of PATHEXT, in their order.
        let windows = exists(&[
            "/two/acme.EXE",
            "/two/acme.exe",
            "/one/acme.CMD",
            "/one/acme",
        ]);
        let pathext = env(&[("PATHEXT", ".EXE;.CMD")]);
        assert_eq!(
            find_command("acme", &dirs, &pathext, System::Windows, &windows),
            Some(PathBuf::from("/one/acme.CMD"))
        );
        assert_eq!(
            find_command("acme.exe", &dirs, &pathext, System::Windows, &windows),
            Some(PathBuf::from("/two/acme.exe"))
        );
        // A path is not looked up.
        assert_eq!(
            find_command("./acme", &dirs, &env(&[]), System::Unix, &unix),
            Some(PathBuf::from("./acme"))
        );
        assert!(is_a_path("bin\\acme", System::Windows));
        assert!(!is_a_path("bin\\acme", System::Unix));
        assert_eq!(
            find_command("none", &dirs, &env(&[]), System::Unix, &unix),
            None
        );
    }

    #[test]
    fn the_order_of_the_tools_is_the_order_codebase_toml_writes_them() {
        let text = "schema = 1\n[toolchain.tools]\nzeta = \"1.0.0\"\nalpha = \"2.0.0\"\nmid = { version = \"3.0.0\" }\n";
        assert_eq!(written_order(text), ["zeta", "alpha", "mid"]);
        assert!(written_order("not toml [").is_empty());
    }
}
