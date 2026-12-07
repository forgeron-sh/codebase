//! What an engine said (MIS-0098): after a task an engine made ends, its captured output is read
//! by the parser its adapter names, the diagnostics are stamped with the capability, the engine
//! and the pin of the tool, printed after the summary as findings, and written in the run JSON.
//! The report never changes what the task is: a parse error is CBK-0661 and the exit code stays
//! the one the task had.

use std::path::Path;

use codebase_diagnostic::{Diagnostic, named, stamp};
use codebase_model::contract::{Contract, ToolchainEntry};
use codebase_plan::{Plan, codes};
use codebase_store::escape_control;

/// The file that governs a repository-level finding of a SARIF result with no file.
const FALLBACK_PATH: &str = "codebase.toml";

/// The docs link of a diagnostic whose adapter names none: the capability follows.
const DOCS_BASE: &str = "https://docs.codebase.invalid/c/";

/// The logs of the tasks, in the order of the scheduler's tasks: `None` for a task that has no
/// engine or did not run, `Some(None)` when its output was too large to keep.
pub(super) type Logs = Vec<Option<Option<(Vec<u8>, Vec<u8>)>>>;

/// The diagnostics of each task of the plan, in the order of `plan.tasks`, and the text to print.
pub(super) struct Reported {
    pub(super) diagnostics: Vec<Vec<Diagnostic>>,
    pub(super) text: String,
}

/// The pin of `tool` in the toolchain of the contract: its exact version, or what the native
/// file it is read from holds; `unknown` when neither is written.
pub(crate) fn pin(contract: &Contract, root: &Path, tool: &str) -> String {
    let Some(toolchain) = &contract.toolchain else {
        return "unknown".to_owned();
    };
    let entry = match tool {
        "node" => toolchain.node.as_ref(),
        "bun" => toolchain.bun.as_ref(),
        "rust" => toolchain.rust.as_ref(),
        "go" => toolchain.go.as_ref(),
        "python" => toolchain.python.as_ref(),
        other => toolchain.tools.get(other),
    };
    match entry {
        Some(ToolchainEntry::Version(version)) => version.clone(),
        Some(ToolchainEntry::Spec(spec)) => spec
            .version
            .clone()
            .or_else(|| {
                let from = spec.from.as_deref()?;
                let file = codebase_tools::native_file(from);
                let text = std::fs::read_to_string(root.join(file)).ok()?;
                codebase_tools::native_pin(from, &text).map(|pin| pin.value)
            })
            .unwrap_or_else(|| "unknown".to_owned()),
        None => "unknown".to_owned(),
    }
}

/// Writes the config each engine task of the plan holds (MIS-0100) under `.codebase/engines/`,
/// before any task starts. The path is content-addressed (`<engine>/<digest>/<file>`), so a file
/// that is already there with the bytes asked for is left alone, and anything else is written to
/// a temporary file in its directory and renamed onto it: two runs at once leave one file, and
/// a reader never sees half of one. No directory of the path may be a link, so that nothing is
/// written outside the repository through one.
pub(super) fn write_configs(plan: &Plan, root: &Path) -> Result<(), String> {
    let mut done: Vec<&str> = Vec::new();
    for task in &plan.tasks {
        let Some(config) = task
            .engine
            .as_ref()
            .and_then(|engine| engine.config.as_ref())
        else {
            continue;
        };
        if done.contains(&config.path.as_str()) {
            continue;
        }
        done.push(&config.path);
        write_config(root, &config.path, &config.bytes)
            .map_err(|problem| format!("cannot write the config `{}`: {problem}", config.path))?;
    }
    Ok(())
}

fn write_config(root: &Path, path: &str, bytes: &[u8]) -> Result<(), String> {
    let target = root.join(path);
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    let Some((_, directories)) = parts.split_last() else {
        return Err("the path is empty".to_owned());
    };
    for part in directories {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(found) if found.is_dir() => {}
            Ok(found) if found.file_type().is_symlink() => {
                return Err(format!(
                    "`{}` is a link: a config is never written through one",
                    at.display()
                ));
            }
            Ok(_) => return Err(format!("`{}` is not a directory", at.display())),
            Err(_) => match std::fs::create_dir(&at) {
                Ok(()) => {}
                // Another run made it between the look and the creation: look again.
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let found = std::fs::symlink_metadata(&at)
                        .map_err(|error| format!("`{}`: {error}", at.display()))?;
                    if !found.is_dir() {
                        return Err(format!("`{}` is not a directory", at.display()));
                    }
                }
                Err(error) => return Err(format!("`{}`: {error}", at.display())),
            },
        }
    }
    // A regular file with these bytes is the config already; a link or another content is
    // replaced, whole, by the rename.
    if let Ok(found) = std::fs::symlink_metadata(&target)
        && found.is_file()
        && std::fs::read(&target).is_ok_and(|have| have == bytes)
    {
        return Ok(());
    }
    codebase_template::write_atomic(&target, bytes).map_err(|error| error.to_string())
}

/// The text a log is read from: the standard output, or the standard error when the standard
/// output is empty (a parser reads one stream: a tool prints its report on one, and the notes
/// of its launcher on the other).
fn input(out: Vec<u8>, err: Vec<u8>) -> Vec<u8> {
    if out.iter().all(u8::is_ascii_whitespace) {
        err
    } else {
        out
    }
}

/// Escapes every line of `text` for the terminal.
fn safe(text: &str) -> String {
    text.lines()
        .map(|line| format!("{}\n", escape_control(line)))
        .collect()
}

/// Reads the logs of the tasks an engine made. `logs` is in the order of the tasks given to the
/// scheduler, the `offset` built-in steps first; an entry is `None` for a task that has no
/// engine or did not run, `Some(None)` when its output was too large to keep.
pub(super) fn report(
    plan: &Plan,
    contract: &Contract,
    root: &Path,
    offset: usize,
    mut logs: Logs,
) -> Reported {
    let absolute = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let root_text = absolute.to_string_lossy().into_owned();
    let mut diagnostics = Vec::with_capacity(plan.tasks.len());
    let mut text = String::new();
    for (index, task) in plan.tasks.iter().enumerate() {
        let found = task.engine.as_ref().and_then(|info| {
            let taken = logs.get_mut(offset + index).and_then(Option::take)?;
            Some((info, taken))
        });
        let Some((info, taken)) = found else {
            diagnostics.push(Vec::new());
            continue;
        };
        let Some(parser) = info.parse.as_deref() else {
            diagnostics.push(Vec::new());
            continue;
        };
        let version = pin(contract, root, &info.tool);
        let outcome = match taken {
            None => Err("its output is larger than the run keeps".to_owned()),
            Some((out, err)) => named::parse(
                parser,
                &info.parse_options,
                &named::Context {
                    root: Some(&root_text),
                    fallback_path: Some(FALLBACK_PATH),
                },
                &input(out, err),
            )
            .map_err(|error| error.to_string()),
        };
        match outcome {
            Ok(parsed) => {
                let parsed = stamp(parsed, &info.capability, &info.engine, &version);
                if !parsed.is_empty() {
                    text.push_str(&format!(
                        "{}: {} from {} {}\n",
                        escape_control(&task.id),
                        if parsed.len() == 1 {
                            "1 diagnostic".to_owned()
                        } else {
                            format!("{} diagnostics", parsed.len())
                        },
                        escape_control(&info.engine),
                        escape_control(&version)
                    ));
                    let why = format!(
                        "the engine `{}` reports it for the capability `{}`",
                        info.engine, info.capability
                    );
                    for diagnostic in &parsed {
                        let finding =
                            diagnostic.to_finding(codes::ENGINE_DIAGNOSTIC, &why, DOCS_BASE);
                        text.push_str(&safe(&codebase_report::render_finding(&finding)));
                        text.push('\n');
                    }
                }
                diagnostics.push(parsed);
            }
            Err(problem) => {
                let origin = task.defined.first();
                let found = codebase_tools::Diagnostic::new(
                    codes::OUTPUT_NOT_PARSED,
                    format!(
                        "`{}`: the output of the engine `{}` was not read by its parser `{parser}` (the tool is pinned at {version}): {problem}",
                        task.id, info.engine
                    ),
                    "the report is only what the engine printed; the exit code of the task is its verdict and does not change",
                    format!(
                        "fix the `parse` of the engine `{}` or the command it runs; see docs/diagnostics.md",
                        info.engine
                    ),
                    origin.map_or("codebase.toml", |o| o.file.as_str()),
                    "",
                    origin.map(|o| o.line),
                );
                text.push_str(&safe(&found.render()));
                text.push('\n');
                diagnostics.push(Vec::new());
            }
        }
    }
    Reported { diagnostics, text }
}
