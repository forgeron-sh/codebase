//! `codebase check` and `codebase commit-msg`: the rules of the contract over the repository
//! of the current directory (design/03 section 3, design/10 section 2).
//!
//! The exit codes of design/03 section 6: 0 conform, 1 non-conform (an error finding, or a
//! warning with `--strict`), 2 the contract is invalid, 3 internal error, 4 environment
//! problem (no `git`, not a repository, no clock).

use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use codebase_contract::{Contract, Date, Diagnostic, check, codes as contract_codes, parse};
use codebase_model::CONTRACT_FILE;
use codebase_report::{
    DEFAULT_SARIF_CATEGORY, sarif_drop_line, to_github, to_json, to_sarif_with, to_text,
};
use codebase_rules::{Evaluation, Failure, Host, Input, evaluate_with, exit_code};

use crate::extends::Fragment;
use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT, fail, load_model, say};

const EXIT_INTERNAL: u8 = 3;

/// How findings are printed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
    Sarif,
    Github,
}

/// What the command line asked for.
pub(crate) struct Options {
    pub(crate) strict: bool,
    pub(crate) staged: bool,
    pub(crate) format: Format,
    /// Run the delegate rules: their tools are started (`--delegates`).
    pub(crate) delegates: bool,
    /// Today's date; the system clock when absent. Tests inject a fixed one.
    pub(crate) today: Option<Date>,
}

/// The options of `codebase check` for CI (MIS-0040, `docs/ci.md`).
#[derive(Default)]
pub(crate) struct Ci {
    /// `--annotate github`: post the findings to the GitHub Checks API.
    pub(crate) annotate: bool,
    /// `--sarif-category`, already checked; the default category when absent.
    pub(crate) sarif_category: Option<String>,
}

/// Today's date from the system clock, or `None` when the clock is unusable.
pub(crate) fn system_today() -> Option<Date> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Date::from_unix_days(i64::try_from(seconds / 86_400).ok()?)
}

/// Reads and validates `codebase.toml`. An expired waiver is not a problem of the contract
/// here: it is a finding of the run, so the contract is parsed again without the date.
pub(crate) fn load_contract(now: Date) -> Result<(Contract, String), ExitCode> {
    load_contract_with_fragments(now).map(|(contract, text, _)| (contract, text))
}

/// [`load_contract`], and the fragments of the layers it merged, in order.
pub(crate) fn load_contract_with_fragments(
    now: Date,
) -> Result<(Contract, String, Vec<Fragment>), ExitCode> {
    load_everything(now).map(|(text, loaded)| (loaded.contract, text, loaded.fragments))
}

/// [`load_contract_with_fragments`], with the contract alone and the capability model too.
pub(crate) fn load_everything(now: Date) -> Result<(String, crate::extends::Loaded), ExitCode> {
    let file = CONTRACT_FILE;
    let text = match fs::read_to_string(Path::new(file)) {
        Ok(text) => text,
        Err(error) => {
            let diagnostic = Diagnostic::new(
                contract_codes::UNREADABLE,
                format!("cannot read `{file}`: {error}"),
                "the rules are the ones of the contract",
                "run the command at the root of the repository, where codebase.toml is",
                None,
            );
            return Err(fail(file, "", &[diagnostic], EXIT_CONTRACT));
        }
    };
    // The layers, and the workflow problems of the merged contract: the one check every
    // loader of the contract shares (`extends::load`).
    match contract_of(&text, now) {
        Ok(contract) => crate::extends::load_full(contract, &text).map(|loaded| (text, loaded)),
        Err(diagnostics) => Err(fail(file, &text, &diagnostics, EXIT_CONTRACT)),
    }
}

/// The contract of the text `text` of `codebase.toml`, validated as of `now`. An expired
/// waiver is not a problem of the contract: it is a finding of the run. Also used for the
/// contract at the merge base of `--affected`, which is not on disk.
pub(crate) fn contract_of(text: &str, now: Date) -> Result<Contract, Vec<Diagnostic>> {
    match check(text, now) {
        Ok(contract) => Ok(contract),
        Err(diagnostics) => {
            let only_expired = diagnostics
                .iter()
                .all(|d| d.code == contract_codes::WAIVER_EXPIRED);
            if only_expired {
                parse(text)
            } else {
                Err(diagnostics)
            }
        }
    }
}

pub(crate) fn clock(today: Option<Date>) -> Result<Date, ExitCode> {
    today.or_else(system_today).ok_or_else(|| {
        say("error: the system clock cannot be read; pass `--today YYYY-MM-DD`");
        ExitCode::from(EXIT_ENVIRONMENT)
    })
}

fn run_rules(
    contract: &Contract,
    text: &str,
    now: Date,
    staged: bool,
    commit_message: Option<&str>,
    delegates: bool,
    loaded: Option<&crate::extends::Loaded>,
) -> Result<Evaluation, ExitCode> {
    let (source, workspace) = load_model(contract, text)?;
    // What `codebase capabilities` prints: the rule `capability-missing` reads it (MIS-0099).
    // A commit message is checked on its own and needs none.
    let capability_lines = loaded
        .filter(|_| commit_message.is_none())
        .map(|loaded| crate::capabilities::project_lines(loaded, &workspace, None, now))
        .unwrap_or_default();
    let staged_files = if staged {
        match source.staged_files() {
            Ok(files) => Some(files),
            Err(error) => {
                let diagnostic = Diagnostic::new(
                    codebase_model::codes::SOURCE,
                    error.message,
                    "`--staged` looks at the files staged in git",
                    "run `git status` in this directory to see what fails",
                    None,
                );
                return Err(fail(CONTRACT_FILE, text, &[diagnostic], EXIT_ENVIRONMENT));
            }
        }
    } else {
        None
    };
    let input = Input {
        contract,
        contract_text: Some(text),
        workspace: &workspace,
        source: &source,
        now,
        staged: staged_files.as_deref(),
        commit_message,
        capabilities: &capability_lines,
    };
    let host = if delegates {
        match std::env::current_dir() {
            Ok(root) => Some(Host::from_process(&root)),
            Err(error) => {
                say(&format!(
                    "error: cannot find the current directory to run the delegate rules in: {error}"
                ));
                return Err(ExitCode::from(EXIT_ENVIRONMENT));
            }
        }
    } else {
        None
    };
    match evaluate_with(&input, host.as_ref()) {
        Ok(evaluation) => Ok(evaluation),
        Err(Failure::Contract(diagnostics)) => {
            Err(fail(CONTRACT_FILE, text, &diagnostics, EXIT_CONTRACT))
        }
        Err(Failure::Environment {
            rule,
            program,
            install,
        }) => {
            say(&format!(
                "error: rule `{rule}` needs `{program}`, which is not on the PATH"
            ));
            say(&format!("   = fix: {install}"));
            Err(ExitCode::from(EXIT_ENVIRONMENT))
        }
        Err(failure @ Failure::Source { .. }) => {
            say(&format!("internal error: {failure}"));
            say("this is a bug in codebase, not in the repository: please report it");
            Err(ExitCode::from(EXIT_INTERNAL))
        }
    }
}

/// The rules of the contract over the repository of the current directory, not yet printed.
/// The error is the exit code, after the problem has been reported.
pub(crate) fn evaluate(options: &Options) -> Result<Evaluation, ExitCode> {
    let now = clock(options.today)?;
    let (text, loaded) = load_everything(now)?;
    evaluate_loaded(options, now, &loaded, &text)
}

/// [`evaluate`] over a contract that is already loaded: a hook loads it once and hands it down
/// (MIS-0094, NB-0126 N1).
pub(crate) fn evaluate_loaded(
    options: &Options,
    now: Date,
    loaded: &crate::extends::Loaded,
    text: &str,
) -> Result<Evaluation, ExitCode> {
    let contract = &loaded.contract;
    let mut evaluation = run_rules(
        contract,
        text,
        now,
        options.staged,
        None,
        options.delegates,
        Some(loaded),
    )?;
    // The tool entries of the lock are checked by `codebase-tools`; a waiver does not apply.
    if let Some(found) = crate::tool_check::findings(Path::new("."), contract) {
        evaluation.rules += 1;
        evaluation.findings.extend(found);
        evaluation
            .findings
            .sort_by(|a, b| a.order().cmp(&b.order()));
    }
    Ok(evaluation)
}

/// `codebase check [--staged] [--strict] [--format text|json|sarif|github]`.
pub(crate) fn run(options: &Options) -> ExitCode {
    run_ci(options, &Ci::default())
}

/// [`run`], with `--annotate github` and `--sarif-category`. The exit code is the check's,
/// whatever `--annotate` does.
pub(crate) fn run_ci(options: &Options, ci: &Ci) -> ExitCode {
    let evaluation = match evaluate(options) {
        Ok(evaluation) => evaluation,
        Err(code) => return code,
    };
    finish(options, ci, &evaluation)
}

/// [`run`] over a contract that is already loaded (a hook, MIS-0094).
pub(crate) fn run_with(
    options: &Options,
    now: Date,
    loaded: &crate::extends::Loaded,
    text: &str,
) -> ExitCode {
    match evaluate_loaded(options, now, loaded, text) {
        Ok(evaluation) => finish(options, &Ci::default(), &evaluation),
        Err(code) => code,
    }
}

fn finish(options: &Options, ci: &Ci, evaluation: &Evaluation) -> ExitCode {
    let category = ci
        .sarif_category
        .as_deref()
        .unwrap_or(DEFAULT_SARIF_CATEGORY);
    print_findings_in(evaluation, options.format, category);
    if ci.annotate {
        crate::annotate::github(&evaluation.findings);
    }
    ExitCode::from(exit_code(&evaluation.findings, options.strict))
}

/// `codebase commit-msg FILE`: the message of the commit being made, from the hook.
pub(crate) fn commit_message(file: &str, format: Format, today: Option<Date>) -> ExitCode {
    let now = match clock(today) {
        Ok(now) => now,
        Err(code) => return code,
    };
    let (text, loaded) = match load_everything(now) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    commit_message_with(file, format, now, &loaded, &text)
}

/// [`commit_message`] over a contract that is already loaded (a hook, MIS-0094).
pub(crate) fn commit_message_with(
    file: &str,
    format: Format,
    now: Date,
    loaded: &crate::extends::Loaded,
    text: &str,
) -> ExitCode {
    let message = match fs::read_to_string(file) {
        Ok(message) => message,
        Err(error) => {
            eprintln!("error: cannot read the commit message `{file}`: {error}");
            return ExitCode::from(EXIT_ENVIRONMENT);
        }
    };
    let evaluation = match run_rules(
        &loaded.contract,
        text,
        now,
        false,
        Some(&message),
        false,
        None,
    ) {
        Ok(evaluation) => evaluation,
        Err(code) => return code,
    };
    print_findings(&evaluation, format);
    ExitCode::from(exit_code(&evaluation.findings, false))
}

/// Prints the findings on standard output in `format` (SARIF in the default category).
pub(crate) fn print_findings(evaluation: &Evaluation, format: Format) {
    print_findings_in(evaluation, format, DEFAULT_SARIF_CATEGORY);
}

/// Prints the findings on standard output in `format`; for SARIF, in `category`, and the line
/// that says what a limit of GitHub dropped on standard error.
fn print_findings_in(evaluation: &Evaluation, format: Format, category: &str) {
    let rendered = match format {
        Format::Text => to_text(
            &evaluation.findings,
            evaluation.waived.len(),
            evaluation.rules,
        ),
        Format::Json => to_json(
            &evaluation.findings,
            evaluation.waived.len(),
            evaluation.rules,
        ),
        Format::Sarif => {
            let sarif = to_sarif_with(&evaluation.findings, category);
            print!("{}", sarif.text);
            if let Some(line) = sarif_drop_line(&sarif) {
                eprintln!("{line}");
            }
            return;
        }
        Format::Github => to_github(&evaluation.findings),
    };
    print!("{rendered}");
}
