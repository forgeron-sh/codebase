//! `codebase capabilities [--project <id>] [--json]`: for each project, the capabilities its
//! kind requires and the engine each one resolves to, from the contract, its layers and the
//! workspace model (DEC-0071, `docs/capabilities.md`). The tools are neither looked for nor
//! installed nor run, and nothing is written.
//!
//! Exit codes: 0 the table was printed; 1 `--project` names no project; 2 the contract or a
//! capability or engine file of a layer is invalid; 4 the environment (no `git`, not a
//! repository, no clock).

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use codebase_contract::{
    CapabilitiesReport, CapabilityChoice, CapabilityFile, CapabilityLine, CapabilityModel,
    Contract, Date, Diagnostic, Levels, ProjectLine, capability_name_problems, check_engine, codes,
    merge, parse, parse_capability, parse_engine, resolve,
};
use codebase_model::{CONTRACT_FILE, Project, Workspace};
use codebase_rules::Selector;

use crate::check::{clock, load_everything};
use crate::extends::{Fragment, LayerFile, Loaded};
use crate::workspace::{EXIT_CONTRACT, fail, load_model, say};

/// The problems of one file of a layer, with the text they point into.
struct FileProblems {
    label: String,
    text: String,
    diagnostics: Vec<Diagnostic>,
}

fn file_problem(what: String, why: &str, fix: String) -> Diagnostic {
    Diagnostic::new(codes::CAPABILITY_FILE, what, why, fix, None)
}

/// The name of a file of `capabilities/` or `engines/`, without the directory and `.toml`.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".toml").unwrap_or(name)
}

/// The capabilities and the engines of the layers, in the order of `extends`: a file of a later
/// layer replaces the one of the same name of an earlier layer. Every file is parsed, and every
/// engine is checked against the capabilities that remain.
fn build_model(files: &[LayerFile]) -> Result<CapabilityModel, Vec<FileProblems>> {
    let mut problems = Vec::new();
    let mut model = CapabilityModel::default();
    let mut engine_sources: BTreeMap<String, &LayerFile> = BTreeMap::new();
    let label = |file: &LayerFile| format!("{}:{}", file.layer, file.path);
    for file in files.iter().filter(|f| f.path.starts_with("capabilities/")) {
        match parse_capability(&file.text) {
            Ok(parsed) => {
                if parsed.name == stem(&file.path) {
                    model.capabilities.insert(parsed.name.clone(), parsed);
                } else {
                    problems.push(FileProblems {
                        label: label(file),
                        text: file.text.clone(),
                        diagnostics: vec![file_problem(
                            format!(
                                "`{}` defines the capability `{}`, which is not the name of the file",
                                file.path, parsed.name
                            ),
                            "a capability file is named after the capability it defines",
                            format!("rename the file to `capabilities/{}.toml`, or fix `name`", parsed.name),
                        )],
                    });
                }
            }
            Err(diagnostics) => problems.push(FileProblems {
                label: label(file),
                text: file.text.clone(),
                diagnostics,
            }),
        }
    }
    for file in files.iter().filter(|f| f.path.starts_with("engines/")) {
        match parse_engine(&file.text) {
            Ok(parsed) => {
                if parsed.engine == stem(&file.path) {
                    engine_sources.insert(parsed.engine.clone(), file);
                    model.engines.insert(parsed.engine.clone(), parsed);
                } else {
                    problems.push(FileProblems {
                        label: label(file),
                        text: file.text.clone(),
                        diagnostics: vec![file_problem(
                            format!(
                                "`{}` defines the engine `{}`, which is not the name of the file",
                                file.path, parsed.engine
                            ),
                            "an engine file is named after the engine it defines",
                            format!(
                                "rename the file to `engines/{}.toml`, or fix `engine`",
                                parsed.engine
                            ),
                        )],
                    });
                }
            }
            Err(diagnostics) => problems.push(FileProblems {
                label: label(file),
                text: file.text.clone(),
                diagnostics,
            }),
        }
    }
    let known: &BTreeMap<String, CapabilityFile> = &model.capabilities;
    for (name, engine) in &model.engines {
        let Some(source) = engine_sources.get(name) else {
            continue;
        };
        let diagnostics = check_engine(&source.text, engine, known);
        if !diagnostics.is_empty() {
            problems.push(FileProblems {
                label: label(source),
                text: source.text.clone(),
                diagnostics,
            });
        }
    }
    if problems.is_empty() {
        Ok(model)
    } else {
        Err(problems)
    }
}

/// The model of the layers' files, and the capability names of the merged contract checked
/// against it: what every command that loads the contract reports (exit 2) with the workflows.
pub(crate) fn check_merged(
    contract: &Contract,
    text: &str,
    files: &[LayerFile],
) -> Result<CapabilityModel, ExitCode> {
    let model = match build_model(files) {
        Ok(model) => model,
        Err(problems) => {
            let mut exit = ExitCode::from(EXIT_CONTRACT);
            for problem in &problems {
                exit = fail(
                    &problem.label,
                    &problem.text,
                    &problem.diagnostics,
                    EXIT_CONTRACT,
                );
            }
            return Err(exit);
        }
    };
    let known: Vec<&str> = model.capabilities.keys().map(String::as_str).collect();
    let found = capability_name_problems(text, contract, &known);
    if found.is_empty() {
        Ok(model)
    } else {
        Err(fail(CONTRACT_FILE, text, &found, EXIT_CONTRACT))
    }
}

/// The `[capabilities.*]` tables of each layer, in the order of `extends`, from its contract
/// fragments (`rules/<name>/rule.toml`, which may carry any table of the contract).
fn layer_tables(fragments: &[Fragment]) -> Vec<(String, BTreeMap<String, CapabilityChoice>)> {
    let mut tables: Vec<(String, Contract)> = Vec::new();
    for fragment in fragments {
        let Ok(parsed) = parse(&fragment.text) else {
            continue;
        };
        match tables.last_mut() {
            Some((layer, merged)) if *layer == fragment.layer => {
                if let Ok(next) = merge(merged, &parsed) {
                    *merged = next;
                }
            }
            _ => tables.push((fragment.layer.clone(), parsed)),
        }
    }
    tables
        .into_iter()
        .map(|(layer, contract)| (layer, contract.capabilities))
        .collect()
}

/// Whether `selectors` (the `selectors` of a capability file) include `project`: an empty list
/// means every project, and a selector that does not parse (it was refused at load) matches
/// nothing. A capability a project is not selected for is not required of it (MIS-0099).
fn selected(selectors: &[String], project: &Project) -> bool {
    selectors.is_empty()
        || selectors
            .iter()
            .filter_map(|text| Selector::parse(text).ok())
            .any(|selector| selector.matches(project))
}

/// One line per project, with the capabilities its kind requires and the engine each resolves
/// to: what `codebase capabilities` prints and what the rule `capability-missing` reads.
/// `only` keeps one project.
pub(crate) fn project_lines(
    loaded: &Loaded,
    workspace: &Workspace,
    only: Option<&str>,
    now: Date,
) -> Vec<ProjectLine> {
    let layers = layer_tables(&loaded.fragments);
    let mut lines = Vec::new();
    for found in workspace
        .projects
        .iter()
        .filter(|p| only.is_none_or(|wanted| p.id == wanted))
    {
        let kind = found
            .kind
            .as_deref()
            .and_then(|name| loaded.contract.kinds.get(name));
        let required: BTreeSet<&str> = kind
            .map(|k| k.requires_capabilities.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let mut capabilities = Vec::new();
        for capability in required {
            let wanted = loaded
                .model
                .capabilities
                .get(capability)
                .is_none_or(|definition| selected(&definition.selectors, found));
            if !wanted {
                continue;
            }
            let levels = Levels {
                project: loaded
                    .contract
                    .project
                    .get(&found.id)
                    .and_then(|over| over.capabilities.get(capability)),
                kind: kind.and_then(|k| k.capabilities.get(capability)),
                repository: loaded.own.capabilities.get(capability),
                layers: layers
                    .iter()
                    .filter_map(|(source, table)| {
                        table
                            .get(capability)
                            .map(|choice| (source.as_str(), choice))
                    })
                    .collect(),
            };
            let resolution = resolve(capability, &loaded.model, &levels, Some(now));
            capabilities.push(CapabilityLine::from(&resolution));
        }
        lines.push(ProjectLine {
            project: found.id.clone(),
            kind: found.kind.clone(),
            capabilities,
        });
    }
    lines
}

pub(crate) fn run(project: Option<&str>, json: bool, today: Option<Date>) -> ExitCode {
    let now = match clock(today) {
        Ok(now) => now,
        Err(code) => return code,
    };
    let (text, loaded) = match load_everything(now) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let (_, workspace) = match load_model(&loaded.contract, &text) {
        Ok(model) => model,
        Err(code) => return code,
    };
    if let Some(wanted) = project
        && !workspace.projects.iter().any(|p| p.id == wanted)
    {
        let ids: Vec<&str> = workspace.projects.iter().map(|p| p.id.as_str()).collect();
        say(&format!(
            "error: there is no project `{wanted}`; the projects are: {}",
            ids.join(", ")
        ));
        return ExitCode::from(1);
    }
    let lines = project_lines(&loaded, &workspace, project, now);
    let report = CapabilitiesReport::new(lines);
    if json {
        crate::print::stdout(&report.to_json());
    } else {
        let table = report.to_text();
        if table.is_empty() {
            crate::print::stdout(
                "no project requires a capability: add `requires_capabilities` to a kind\n",
            );
        } else {
            crate::print::stdout(&table);
        }
    }
    ExitCode::SUCCESS
}
