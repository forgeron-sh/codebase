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

const EXIT_MANIFEST: u8 = 1;
const EXIT_CONTRACT: u8 = 2;
const EXIT_ENVIRONMENT: u8 = 4;

fn fail(file: &str, source: &str, diagnostics: &[Diagnostic], exit: u8) -> ExitCode {
    for diagnostic in diagnostics {
        // The location of a manifest error is a line of the manifest named in the message,
        // not of the contract: show it in the message only.
        if diagnostic.code == codes::MANIFEST {
            let plain = Diagnostic {
                location: None,
                ..diagnostic.clone()
            };
            eprintln!("{}", plain.render(file, source));
        } else {
            eprintln!("{}", diagnostic.render(file, source));
        }
    }
    if diagnostics.len() > 1 {
        eprintln!("error: {} problems", diagnostics.len());
    }
    ExitCode::from(exit)
}

fn exit_of(diagnostics: &[Diagnostic]) -> u8 {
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
            return fail(file, &text, &[diagnostic], EXIT_ENVIRONMENT);
        }
    };
    match build_workspace(&contract, Some(&text), &source) {
        Ok(workspace) => {
            if json {
                print!("{}", workspace.to_json());
            } else {
                print!("{}", summary(&workspace));
            }
            ExitCode::SUCCESS
        }
        Err(diagnostics) => {
            let exit = if diagnostics.iter().any(|d| d.code == codes::SOURCE) {
                EXIT_ENVIRONMENT
            } else {
                exit_of(&diagnostics)
            };
            fail(file, &text, &diagnostics, exit)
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
