//! `codebase workspace [--json]`: the workspace model of the repository in the current
//! directory (design/03 section 1), built from `codebase.toml`, the files git tracks and the
//! native manifests. No network, no resolver.
//!
//! Exit codes (design/03 section 6): 0 the model was printed; 1 a manifest cannot be read;
//! 2 the contract is invalid or missing; 4 the environment is wrong (no `git`, not in a
//! repository).

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Diagnostic, codes as contract_codes, parse};
use codebase_ecosystems::build_workspace;
use codebase_model::{CONTRACT_FILE, EdgeSource, Workspace, codes};
use codebase_vcs::{GitErrorKind, GitSource};

pub(crate) const EXIT_MANIFEST: u8 = 1;
pub(crate) const EXIT_CONTRACT: u8 = 2;
pub(crate) const EXIT_ENVIRONMENT: u8 = 4;

thread_local! {
    /// Where the diagnostics of this thread go while a command is evaluated in process by
    /// another command (`codebase status` runs the check this way): `None` is standard error.
    static CAPTURED: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Says one line of a diagnostic on standard error, or keeps it when [`captured`] is running.
pub(crate) fn say(line: &str) {
    let kept = CAPTURED.with(|slot| match slot.borrow_mut().as_mut() {
        Some(lines) => {
            lines.push(line.to_owned());
            true
        }
        None => false,
    });
    if !kept {
        eprintln!("{line}");
    }
}

/// Runs `body` with what it says through [`say`] kept instead of printed, and returns the lines
/// beside its result.
pub(crate) fn captured<T>(body: impl FnOnce() -> T) -> (T, Vec<String>) {
    CAPTURED.with(|slot| *slot.borrow_mut() = Some(Vec::new()));
    let result = body();
    let lines = CAPTURED.with(|slot| slot.borrow_mut().take().unwrap_or_default());
    (result, lines)
}

pub(crate) fn fail(file: &str, source: &str, diagnostics: &[Diagnostic], exit: u8) -> ExitCode {
    for diagnostic in diagnostics {
        // The location of a manifest error is a line of the manifest named in the message,
        // not of the contract: show it in the message only.
        if diagnostic.code == codes::MANIFEST {
            let plain = Diagnostic {
                location: None,
                ..diagnostic.clone()
            };
            say(&plain.render(file, source));
        } else {
            say(&diagnostic.render(file, source));
        }
    }
    if diagnostics.len() > 1 {
        say(&format!("error: {} problems", diagnostics.len()));
    }
    ExitCode::from(exit)
}

pub(crate) fn exit_of(diagnostics: &[Diagnostic]) -> u8 {
    if diagnostics.iter().any(|d| d.code != codes::MANIFEST) {
        EXIT_CONTRACT
    } else {
        EXIT_MANIFEST
    }
}

/// Runs the command in the current directory.
pub(crate) fn run(json: bool) -> ExitCode {
    let file = CONTRACT_FILE;
    let text = match fs::read_to_string(Path::new(file)) {
        Ok(text) => text,
        Err(error) => {
            let diagnostic = Diagnostic::new(
                contract_codes::UNREADABLE,
                format!("cannot read `{file}`: {error}"),
                "the workspace is built from the contract and the manifests",
                "run the command at the root of the repository, where codebase.toml is",
                None,
            );
            return fail(file, "", &[diagnostic], EXIT_CONTRACT);
        }
    };
    let contract = match parse(&text) {
        Ok(contract) => contract,
        Err(diagnostics) => return fail(file, &text, &diagnostics, EXIT_CONTRACT),
    };
    let (_, workspace) = match load_model(&contract, &text) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    if json {
        print!("{}", workspace.to_json());
    } else {
        print!("{}", summary(&workspace));
    }
    ExitCode::SUCCESS
}

/// Opens the git repository of the current directory and builds the model of what it tracks.
/// The error is the exit code, after the problem has been reported.
pub(crate) fn load_model(
    contract: &codebase_contract::Contract,
    text: &str,
) -> Result<(GitSource, Workspace), ExitCode> {
    let file = CONTRACT_FILE;
    let source = match GitSource::open(Path::new(".")) {
        Ok(source) => source,
        Err(error) => {
            let fix = match error.kind {
                GitErrorKind::NotInstalled => "install git and make sure `git` is on the PATH",
                GitErrorKind::NotARepository => {
                    "run the command inside a git repository (`git init` creates one)"
                }
                GitErrorKind::Failed => "run `git status` in this directory to see what fails",
            };
            let diagnostic = Diagnostic::new(
                codes::SOURCE,
                error.message,
                "the model is built from the files git tracks",
                fix,
                None,
            );
            return Err(fail(file, text, &[diagnostic], EXIT_ENVIRONMENT));
        }
    };
    match build_workspace(contract, Some(text), &source) {
        Ok(workspace) => Ok((source, workspace)),
        Err(diagnostics) => {
            let exit = if diagnostics.iter().any(|d| d.code == codes::SOURCE) {
                EXIT_ENVIRONMENT
            } else {
                exit_of(&diagnostics)
            };
            Err(fail(file, text, &diagnostics, exit))
        }
    }
}

/// The model for a person: projects, edges, notices.
fn summary(workspace: &Workspace) -> String {
    let mut out = format!("projects ({})\n", workspace.projects.len());
    for project in &workspace.projects {
        out.push_str(&format!(
            "  {}  kind={}  {}\n",
            project.id,
            project.kind.as_deref().unwrap_or("-"),
            project.languages.join(",")
        ));
    }
    out.push_str(&format!("edges ({})\n", workspace.edges.len()));
    for edge in &workspace.edges {
        let (path, line) = match &edge.source {
            EdgeSource::Manifest { path, line } => (path, Some(*line)),
            EdgeSource::Declared { path, line } => (path, *line),
        };
        let place = line.map_or_else(|| path.clone(), |line| format!("{path}:{line}"));
        out.push_str(&format!(
            "  {} -> {}  {}  {}{}\n",
            edge.from,
            edge.to,
            edge.scope.as_str(),
            edge.version_req
                .as_ref()
                .map_or_else(String::new, |req| format!("{req}  ")),
            place
        ));
    }
    if !workspace.notices.is_empty() {
        out.push_str(&format!("notices ({})\n", workspace.notices.len()));
        for notice in &workspace.notices {
            out.push_str(&format!(
                "  {:?} {}: {}\n",
                notice.severity, notice.code, notice.message
            ));
        }
    }
    out
}
