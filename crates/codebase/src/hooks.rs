//! `codebase hook run <event>`, the built-in steps of a git hook, and `codebase hooks install |
//! uninstall | status`, the dispatcher that calls it (MIS-0090, DEC-0067, DEC-0068,
//! `docs/hooks.md`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::{HookEvent, HookStep, OnMissing, hook_on_missing, hook_steps};
use codebase_vcs::{GitErrorKind, HooksLocation, hooks_location};
use serde_json::{Value, json};

use crate::check::{self, Format, Options};
use crate::workspace::{EXIT_ENVIRONMENT, say};

/// Exit status of a hook event that is not served, or a missing argument.
const EXIT_USAGE: u8 = 2;

/// `codebase hook run EVENT [ARGS...]`. Each step of the event runs in order, with the output
/// and the exit code of the command it stands for; the exit code is the first that is not 0.
pub(crate) fn run(event: &str, args: &[String]) -> ExitCode {
    let Some(event) = HookEvent::of(event) else {
        let served: Vec<&str> = HookEvent::ALL.iter().map(|e| e.name()).collect();
        let why = if event == "pre-push" {
            "`pre-push` is not served yet (MIS-0095)".to_owned()
        } else {
            format!("`{event}` is not a git hook that codebase runs")
        };
        eprintln!(
            "error: {why}\n   = fix: `codebase hook run` serves {}",
            served.join(" and ")
        );
        return ExitCode::from(EXIT_USAGE);
    };
    // The steps are read before anything runs: a contract error stops the hook (exit 2).
    let now = match check::clock(None) {
        Ok(now) => now,
        Err(code) => return code,
    };
    let (contract, _) = match check::load_contract(now) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let steps = hook_steps(contract.hooks.as_ref(), event);
    let message_file = args.first();
    if steps.contains(&HookStep::CommitMsg) && message_file.is_none() {
        eprintln!(
            "error: `codebase hook run {}` needs the file of the commit message\n   = fix: git passes it to the hook; by hand, run `codebase hook run {} FILE`",
            event.name(),
            event.name()
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let mut result = ExitCode::SUCCESS;
    for step in steps {
        let code = match step {
            HookStep::Check => check::run(&Options {
                strict: false,
                staged: true,
                format: Format::Text,
                delegates: false,
                today: None,
            }),
            HookStep::CommitMsg => {
                check::commit_message(message_file.map_or("", String::as_str), Format::Text, None)
            }
        };
        if result == ExitCode::SUCCESS {
            result = code;
        }
    }
    result
}

// ------------------------------------------------------------------ the dispatcher

/// The format of the dispatcher: the `v<N>` of its marker line.
const DISPATCHER_VERSION: u32 = 1;
const MARKER: &str = "# codebase-hook v";
const PREVIOUS: &str = "codebase-previous";
const BACKUP: &str = "codebase-backup";
/// Exit status of an install that was refused.
const EXIT_REFUSED: u8 = 1;

/// The text of the dispatcher of `event`: a short POSIX `sh` script (design/17 section 5). It
/// looks for `codebase` on `PATH`, then in `$CODEBASE_HOME/bin`, and runs `codebase hook run`;
/// when it finds none it says so on one line and passes or fails as `on_missing` says. A hook
/// that install moved aside runs after Codebase's steps, with the same arguments. It reads no
/// standard input.
fn dispatcher(event: HookEvent, on_missing: OnMissing) -> String {
    let when_missing = match on_missing {
        OnMissing::Warn => "",
        OnMissing::Fail => "  status=1\n",
    };
    format!(
        "#!/bin/sh\n{MARKER}{DISPATCHER_VERSION}\n# codebase {version}\n# on_missing = {word}\n\
         # Written by `codebase hooks install`; `codebase hooks uninstall` removes it.\n\
         hook={name}\nstatus=0\n\
         if command -v codebase >/dev/null 2>&1; then\n\
         \x20 codebase hook run \"$hook\" \"$@\" || status=$?\n\
         elif [ -n \"${{CODEBASE_HOME:-}}\" ] && [ -f \"$CODEBASE_HOME/bin/codebase\" ]; then\n\
         \x20 \"$CODEBASE_HOME/bin/codebase\" hook run \"$hook\" \"$@\" || status=$?\n\
         else\n\
         \x20 echo \"codebase: not found on PATH or in CODEBASE_HOME, the $hook hook did not run\" >&2\n\
         {when_missing}fi\n\
         case $0 in */*) dir=${{0%/*}} ;; *) dir=. ;; esac\n\
         previous=\"$dir/$hook.{PREVIOUS}\"\n\
         if [ -f \"$previous\" ]; then\n\
         \x20 \"$previous\" \"$@\" || {{ code=$?; [ \"$status\" -ne 0 ] || status=$code; }}\n\
         fi\n\
         exit \"$status\"\n",
        version = env!("CARGO_PKG_VERSION"),
        word = on_missing.word(),
        name = event.name(),
    )
}

/// Who owns a hook file.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Owner {
    /// Codebase's dispatcher: the format version and the version of Codebase that wrote it.
    Codebase { format: u32, written_by: String },
    /// A tool that is recognised by what its scripts say.
    Tool(&'static str),
    /// A hook that is no one Codebase knows.
    Other,
}

impl Owner {
    /// The short name of `status --json`.
    fn short(&self) -> &str {
        match self {
            Self::Codebase { .. } => "codebase",
            Self::Tool(name) => name,
            Self::Other => "other",
        }
    }

    /// How an error names it.
    fn shown(&self) -> &str {
        match self {
            Self::Codebase { .. } => "codebase",
            Self::Tool("pre-commit") => "pre-commit (https://pre-commit.com)",
            Self::Tool(name) => name,
            Self::Other => "no tool Codebase knows",
        }
    }
}

/// The owner of a hook file with this text. `in_husky_dir` is `core.hooksPath` ending in
/// `.husky/_`, the directory husky generates.
fn owner_of(text: &str, in_husky_dir: bool) -> Owner {
    let marked = text.lines().take(4).find_map(|line| {
        line.strip_prefix(MARKER)
            .and_then(|number| number.trim().parse::<u32>().ok())
    });
    if let Some(format) = marked {
        let written_by = text
            .lines()
            .take(4)
            .find_map(|line| line.strip_prefix("# codebase "))
            .map(|rest| rest.trim().to_owned())
            .unwrap_or_default();
        return Owner::Codebase { format, written_by };
    }
    if in_husky_dir || text.contains("husky") {
        Owner::Tool("husky")
    } else if text.contains("File generated by pre-commit") {
        Owner::Tool("pre-commit")
    } else if text.contains("LEFTHOOK") {
        Owner::Tool("lefthook")
    } else {
        Owner::Other
    }
}

/// `core.hooksPath` ending in `.husky/_`.
fn is_husky_dir(hooks_path: Option<&str>) -> bool {
    hooks_path.is_some_and(|path| {
        let path = path.trim_end_matches(['/', '\\']);
        path == ".husky/_" || path.ends_with("/.husky/_")
    })
}

/// What a hook file is, for one event.
enum State {
    Absent,
    Ours { stale: bool, written_by: String },
    Foreign(Owner),
}

struct Entry {
    event: HookEvent,
    path: PathBuf,
    state: State,
    /// `<name>.codebase-previous` is there.
    chained: bool,
    backup: bool,
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read `{}`: {error}", path.display())),
    }
}

fn entry_of(
    location: &HooksLocation,
    event: HookEvent,
    on_missing: OnMissing,
) -> Result<Entry, String> {
    let path = location.dir.join(event.name());
    let husky = is_husky_dir(location.hooks_path.as_deref());
    let state = match read_text(&path)? {
        None => State::Absent,
        Some(text) => match owner_of(&text, husky) {
            Owner::Codebase { written_by, .. } => State::Ours {
                stale: text != dispatcher(event, on_missing),
                written_by,
            },
            other @ (Owner::Tool(_) | Owner::Other) => State::Foreign(other),
        },
    };
    let beside = |suffix: &str| location.dir.join(format!("{}.{suffix}", event.name()));
    Ok(Entry {
        event,
        state,
        chained: beside(PREVIOUS).exists(),
        backup: beside(BACKUP).exists(),
        path,
    })
}

/// The hooks directory and the entries of both events, or the exit code after the problem was
/// printed.
fn survey(on_missing: OnMissing) -> Result<(HooksLocation, Vec<Entry>), ExitCode> {
    let cwd = std::env::current_dir().map_err(|error| {
        say(&format!(
            "error: cannot find the current directory: {error}"
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let location = hooks_location(&cwd).map_err(|error| {
        say(&format!("error: {}", error.message));
        if error.kind == GitErrorKind::NotARepository {
            say("   = fix: run the command inside the repository");
        }
        ExitCode::from(EXIT_ENVIRONMENT)
    })?;
    let mut entries = Vec::new();
    for event in HookEvent::ALL {
        match entry_of(&location, event, on_missing) {
            Ok(entry) => entries.push(entry),
            Err(message) => {
                say(&format!("error: {message}"));
                return Err(ExitCode::from(EXIT_ENVIRONMENT));
            }
        }
    }
    Ok((location, entries))
}

/// The `on_missing` of the contract of the current directory, or the exit code after a contract
/// problem was printed.
/// The `on_missing` policy and the steps of each event.
type Policy = (OnMissing, Vec<(HookEvent, Vec<HookStep>)>);

fn policy() -> Result<Policy, ExitCode> {
    let now = check::clock(None)?;
    let (contract, _) = check::load_contract(now)?;
    let steps = HookEvent::ALL
        .iter()
        .map(|event| (*event, hook_steps(contract.hooks.as_ref(), *event)))
        .collect();
    Ok((hook_on_missing(contract.hooks.as_ref()), steps))
}

fn step_name(step: HookStep) -> &'static str {
    match step {
        HookStep::Check => "codebase:check",
        HookStep::CommitMsg => "codebase:commit-msg",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    path.with_file_name(format!("{}.{suffix}", file_name(path)))
}

/// What `install` was asked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Refuse,
    Chain,
}

pub(crate) struct InstallOptions {
    pub(crate) mode: Mode,
    pub(crate) force: bool,
}

fn refuse(lines: &[String]) -> ExitCode {
    for line in lines {
        say(line);
    }
    ExitCode::from(EXIT_REFUSED)
}

/// Writes `text` as an executable file, whole or not at all.
fn write_executable(path: &Path, text: &str) -> Result<(), String> {
    let temporary = beside(path, "codebase-tmp");
    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755))?;
        }
        fs::rename(&temporary, path)
    };
    write().map_err(|error| {
        fs::remove_file(&temporary).ok();
        format!("cannot write `{}`: {error}", path.display())
    })
}

/// `codebase hooks install [--mode refuse|chain] [--force]`.
pub(crate) fn install(options: &InstallOptions) -> ExitCode {
    let (on_missing, steps) = match policy() {
        Ok(found) => found,
        Err(code) => return code,
    };
    let (location, entries) = match survey(on_missing) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let husky = is_husky_dir(location.hooks_path.as_deref());
    // Everything that stops the install is found before anything is written.
    if husky && !options.force {
        return refuse(&[
            format!(
                "error: `core.hooksPath` is `{}`, the directory husky generates: another tool set it",
                location.hooks_path.as_deref().unwrap_or("")
            ),
            "   = why: husky rewrites that directory, and Codebase never edits `core.hooksPath`".to_owned(),
            "   = fix: let husky call `codebase hook run <event>` from its own scripts, or run `codebase hooks install --force` to write the dispatchers there (a hook husky wrote is kept as `<name>.codebase-backup`)".to_owned(),
        ]);
    }
    let mut lines = Vec::new();
    for entry in &entries {
        if let State::Foreign(owner) = &entry.state {
            let wanted = if options.force {
                BACKUP
            } else if options.mode == Mode::Chain {
                PREVIOUS
            } else {
                lines.push(format!(
                    "error: `{}` is a hook that is not Codebase's ({})",
                    entry.path.display(),
                    owner.shown()
                ));
                lines.push("   = why: install does not replace a hook it does not own".to_owned());
                lines.push(format!(
                    "   = fix: `codebase hooks install --mode chain` keeps it as `{}` and runs it after Codebase's steps",
                    beside(&entry.path, PREVIOUS).display()
                ));
                lines.push(format!(
                    "          `codebase hooks install --force` replaces it and keeps `{}`",
                    beside(&entry.path, BACKUP).display()
                ));
                lines.push(
                    "          or remove or move the file yourself and run `codebase hooks install` again".to_owned(),
                );
                continue;
            };
            let target = beside(&entry.path, wanted);
            if target.exists() {
                lines.push(format!(
                    "error: `{}` is not Codebase's and `{}` is already there",
                    entry.path.display(),
                    target.display()
                ));
                lines.push(
                    "   = fix: move or remove the older copy, then run the install again"
                        .to_owned(),
                );
            }
        }
    }
    if !lines.is_empty() {
        return refuse(&lines);
    }
    if let Err(error) = fs::create_dir_all(&location.dir) {
        say(&format!(
            "error: cannot create `{}`: {error}",
            location.dir.display()
        ));
        return ExitCode::from(EXIT_ENVIRONMENT);
    }
    println!("hooks directory: {}", location.dir.display());
    for entry in &entries {
        let shown_steps = steps
            .iter()
            .find(|(event, _)| *event == entry.event)
            .map(|(_, steps)| {
                steps
                    .iter()
                    .map(|step| step_name(*step))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let name = entry.event.name();
        match &entry.state {
            State::Ours { stale: false, .. } => {
                println!("{name}: already installed (runs {shown_steps})");
                continue;
            }
            State::Ours { stale: true, .. } => println!("{name}: refreshed (runs {shown_steps})"),
            State::Absent => println!("{name}: installed (runs {shown_steps})"),
            State::Foreign(_) => {
                let kept = if options.force { BACKUP } else { PREVIOUS };
                let target = beside(&entry.path, kept);
                if let Err(error) = fs::rename(&entry.path, &target) {
                    say(&format!(
                        "error: cannot move `{}` to `{}`: {error}",
                        entry.path.display(),
                        target.display()
                    ));
                    return ExitCode::from(EXIT_ENVIRONMENT);
                }
                println!(
                    "{name}: installed (runs {shown_steps}); the hook that was there is kept as `{}`",
                    target.display()
                );
            }
        }
        if let Err(message) = write_executable(&entry.path, &dispatcher(entry.event, on_missing)) {
            say(&format!("error: {message}"));
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    }
    ExitCode::SUCCESS
}

/// `codebase hooks uninstall`: removes the dispatchers (the files that carry the marker) and
/// puts back what install moved aside. Needs no contract.
pub(crate) fn uninstall() -> ExitCode {
    let (location, entries) = match survey(OnMissing::Warn) {
        Ok(found) => found,
        Err(code) => return code,
    };
    println!("hooks directory: {}", location.dir.display());
    let mut any = false;
    for entry in &entries {
        let name = entry.event.name();
        match &entry.state {
            State::Absent => {}
            State::Foreign(owner) => {
                any = true;
                println!(
                    "{name}: left alone, it is not Codebase's ({})",
                    owner.shown()
                );
            }
            State::Ours { .. } => {
                any = true;
                if let Err(error) = fs::remove_file(&entry.path) {
                    say(&format!(
                        "error: cannot remove `{}`: {error}",
                        entry.path.display()
                    ));
                    return ExitCode::from(EXIT_ENVIRONMENT);
                }
                let mut restored = None;
                for suffix in [PREVIOUS, BACKUP] {
                    let kept = beside(&entry.path, suffix);
                    if kept.exists() && restored.is_none() {
                        if let Err(error) = fs::rename(&kept, &entry.path) {
                            say(&format!(
                                "error: cannot restore `{}`: {error}",
                                kept.display()
                            ));
                            return ExitCode::from(EXIT_ENVIRONMENT);
                        }
                        restored = Some(kept);
                    }
                }
                match restored {
                    Some(kept) => println!("{name}: removed, `{}` put back", kept.display()),
                    None => println!("{name}: removed"),
                }
            }
        }
    }
    if !any {
        println!("nothing to uninstall: no hook of Codebase's here");
    }
    ExitCode::SUCCESS
}

/// `codebase hooks status [--json]`: per event, who owns the hook file, its version, and
/// whether it is stale (written by another version of Codebase, or with another `on_missing`).
pub(crate) fn status(json: bool) -> ExitCode {
    let (on_missing, _) = match policy() {
        Ok(found) => found,
        Err(code) => return code,
    };
    let (location, entries) = match survey(on_missing) {
        Ok(found) => found,
        Err(code) => return code,
    };
    if json {
        let hooks: Vec<Value> = entries.iter().map(entry_json).collect();
        let document = json!({
            "schema": "codebase-hooks-status/1",
            "hooks_dir": location.dir.display().to_string(),
            "core_hooks_path": location.hooks_path,
            "on_missing": on_missing.word(),
            "hooks": hooks,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&document).unwrap_or_default()
        );
        return ExitCode::SUCCESS;
    }
    println!("hooks directory: {}", location.dir.display());
    for entry in &entries {
        let name = entry.event.name();
        let chained = if entry.chained {
            format!(", chains `{}`", beside(&entry.path, PREVIOUS).display())
        } else {
            String::new()
        };
        match &entry.state {
            State::Absent => println!("{name}: not installed{chained}"),
            State::Foreign(owner) => {
                println!("{name}: {} (not Codebase's)", owner.short());
            }
            State::Ours { stale, written_by } => {
                let from = if written_by.is_empty() {
                    String::new()
                } else {
                    format!(" (codebase {written_by})")
                };
                if *stale {
                    println!(
                        "{name}: codebase v{DISPATCHER_VERSION}{from}, stale: run `codebase hooks install` to refresh it{chained}"
                    );
                } else {
                    println!("{name}: codebase v{DISPATCHER_VERSION}{from}, current{chained}");
                }
            }
        }
    }
    ExitCode::SUCCESS
}

fn entry_json(entry: &Entry) -> Value {
    let (owner, version, written_by, stale) = match &entry.state {
        State::Absent => ("none", Value::Null, Value::Null, false),
        State::Foreign(owner) => (owner.short(), Value::Null, Value::Null, false),
        State::Ours { stale, written_by } => (
            "codebase",
            json!(DISPATCHER_VERSION),
            json!(written_by),
            *stale,
        ),
    };
    json!({
        "event": entry.event.name(),
        "file": entry.path.display().to_string(),
        "owner": owner,
        "version": version,
        "codebase": written_by,
        "stale": stale,
        "chained": entry.chained,
        "backup": entry.backup,
    })
}
