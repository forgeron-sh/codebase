//! The `codebase` binary: command line and composition root. Nothing depends on it.

mod workspace;

use std::fs;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Arg, ArgAction, ArgMatches, Command};
use codebase_contract::{Date, Diagnostic, check, codes, parse};

/// The exit status of a contract that is invalid or cannot be read.
const EXIT_INVALID: u8 = 2;

fn command() -> Command {
    Command::new("codebase")
        .version(env!("CARGO_PKG_VERSION"))
        .about("The contract of a repository")
        .subcommand(
            Command::new("check")
                .about("Check the repository against its contract")
                .arg(
                    Arg::new("contract")
                        .long("contract")
                        .action(ArgAction::SetTrue)
                        .required(true)
                        .help("Validate codebase.toml only; reads no other file"),
                )
                .arg(
                    Arg::new("file")
                        .value_name("FILE")
                        .help("The contract to check (default: codebase.toml)"),
                ),
        )
        .subcommand(
            Command::new("workspace")
                .about("Print the workspace model: projects, kinds and edges")
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print the model as JSON (schema codebase-workspace/1)"),
                ),
        )
}

/// Today's date from the system clock, or `None` when the clock is unusable.
fn today() -> Option<Date> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Date::from_unix_days(i64::try_from(seconds / 86_400).ok()?)
}

fn report(file: &str, source: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        eprintln!("{}", diagnostic.render(file, source));
    }
    if diagnostics.len() > 1 {
        eprintln!("error: {} problems in the contract", diagnostics.len());
    }
}

/// `codebase check --contract [FILE]`: exit 0 when the contract is valid, 2 when it is not.
fn check_contract(matches: &ArgMatches) -> ExitCode {
    let file = matches
        .get_one::<String>("file")
        .map_or("codebase.toml", String::as_str);
    let source = match fs::read_to_string(file) {
        Ok(source) => source,
        Err(error) => {
            let diagnostic = Diagnostic::new(
                codes::UNREADABLE,
                format!("cannot read `{file}`: {error}"),
                "the contract is read from this file",
                "pass the path of a codebase.toml, or run the command at the root of the repository",
                None,
            );
            report(file, "", &[diagnostic]);
            return ExitCode::from(EXIT_INVALID);
        }
    };
    let result = match today() {
        Some(today) => check(&source, today),
        None => parse(&source),
    };
    match result {
        Ok(contract) => {
            println!("{file}: contract ok (schema {})", contract.schema);
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            report(file, &source, &diagnostics);
            ExitCode::from(EXIT_INVALID)
        }
    }
}

fn main() -> ExitCode {
    let matches = command().get_matches();
    match matches.subcommand() {
        Some(("check", check_matches)) => check_contract(check_matches),
        Some(("workspace", workspace_matches)) => {
            workspace::run(workspace_matches.get_flag("json"))
        }
        Some(_) | None => {
            println!("codebase {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
    }
}
