//! `codebase hook run <event>`: the built-in steps of a git hook (MIS-0090, DEC-0067,
//! `docs/hooks.md`). The dispatcher that `codebase hooks install` writes calls it.

use std::process::ExitCode;

use codebase_contract::{HookEvent, HookStep, hook_steps};

use crate::check::{self, Format, Options};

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
