//! `codebase explain engine <capability> [<project>...] [--format text|json]` (MIS-0100,
//! DEC-0072): for each project that requires the capability, the engine that runs it and the pin
//! of its tool, the command with the rendered config filled in, each setting that was translated
//! and the key it became, what passed through untouched (`native`, `native_file`), the rendered
//! path and its digest, and the tool config files of the tree that the rendered config makes the
//! tool ignore. Nothing is run and nothing is written: the config is rendered in memory, as when
//! the task is made.
//!
//! Exit codes: 0 printed; 1 a project that does not exist, or settings that cannot be rendered
//! (CBK-0663, CBK-0665 to CBK-0668); 2 the contract is invalid, or the capability is defined by no
//! layer (CBK-0650); 4 no git repository or no clock.

use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Date, Diagnostic, codes, tool_files, unknown_capability};
use codebase_model::{CONTRACT_FILE, Workspace};
use codebase_plan::{
    ConfigLine, EngineExplanation, EngineTask, ExplainedProject, NativeLine, SettingLine,
};
use codebase_store::escape_control;

use crate::check::{clock, load_everything};
use crate::plan::Format;
use crate::workspace::{EXIT_CONTRACT, fail, load_model, say};

/// What `explain engine` was given.
pub(crate) struct Options<'a> {
    pub(crate) capability: &'a str,
    pub(crate) projects: &'a [&'a str],
    pub(crate) format: Format,
}

pub(crate) fn run(options: &Options<'_>, today: Option<Date>) -> ExitCode {
    match explain(options, today) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// The tool config files of the tree that `names` would find from `project` upwards to the root,
/// from the root, sorted.
fn ignored(root: &Path, project: &str, names: &[&str]) -> Vec<String> {
    let mut directories = vec![String::new()];
    let mut at = String::new();
    for part in project.split('/').filter(|p| !p.is_empty() && *p != ".") {
        if !at.is_empty() {
            at.push('/');
        }
        at.push_str(part);
        directories.push(at.clone());
    }
    let mut found = Vec::new();
    for directory in &directories {
        for name in names {
            let path = if directory.is_empty() {
                (*name).to_owned()
            } else {
                format!("{directory}/{name}")
            };
            if std::fs::symlink_metadata(root.join(&path)).is_ok() {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn project_report(
    contract: &codebase_contract::Contract,
    root: &Path,
    project: &str,
    task: &EngineTask,
) -> ExplainedProject {
    let info = &task.info;
    let config = info.config.as_ref();
    let mut native: Vec<NativeLine> = Vec::new();
    let mut native_file = None;
    if let Some(config) = config {
        native.extend(config.native.iter().map(|entry| NativeLine {
            key: entry.key.clone(),
            value: entry.value.clone(),
            source: "native".to_owned(),
        }));
        if let Some((path, entries)) = &config.native_file {
            native_file = Some(path.clone());
            native.extend(entries.iter().map(|entry| NativeLine {
                key: entry.key.clone(),
                value: entry.value.clone(),
                source: "native_file".to_owned(),
            }));
        }
    }
    ExplainedProject {
        project: project.to_owned(),
        engine: info.engine.clone(),
        tool: info.tool.clone(),
        pin: crate::run::engine::pin(contract, root, &info.tool),
        command: task.run.clone(),
        settings: config.map_or_else(Vec::new, |config| {
            config
                .translated
                .iter()
                .map(|t| SettingLine {
                    setting: t.setting.clone(),
                    value: t.value.clone(),
                    key: t.key.clone(),
                    rendered: t.rendered.clone(),
                })
                .collect()
        }),
        native,
        native_file,
        ignored: config.map_or_else(Vec::new, |config| {
            ignored(root, project, tool_files(&config.renderer))
        }),
        config: config.map(|config| ConfigLine {
            renderer: config.renderer.clone(),
            path: config.path.clone(),
            digest: config.digest.clone(),
        }),
    }
}

fn text_of(explanation: &EngineExplanation) -> String {
    if explanation.projects.is_empty() {
        return format!(
            "no project requires `{}` with an engine that runs it\n",
            escape_control(&explanation.capability)
        );
    }
    let mut out = String::new();
    for (index, project) in explanation.projects.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}  {} by {} (tool {} {})\n",
            escape_control(&project.project),
            escape_control(&explanation.capability),
            escape_control(&project.engine),
            escape_control(&project.tool),
            escape_control(&project.pin)
        ));
        out.push_str(&format!(
            "  command  {}\n",
            escape_control(&project.command)
        ));
        if project.config.is_none() {
            out.push_str("  config   none: the engine names no renderer\n");
            continue;
        }
        if project.settings.is_empty() {
            out.push_str("  settings none\n");
        } else {
            out.push_str("  settings\n");
            for line in &project.settings {
                out.push_str(&format!(
                    "    {} = {}  ->  {} = {}\n",
                    escape_control(&line.setting),
                    escape_control(&line.value),
                    escape_control(&line.key),
                    escape_control(&line.rendered)
                ));
            }
        }
        if project.native.is_empty() {
            out.push_str("  native   none\n");
        } else {
            out.push_str("  native   (passed through untouched: not portable to another engine)\n");
            for line in &project.native {
                let from = match (line.source.as_str(), &project.native_file) {
                    ("native_file", Some(file)) => format!("native_file {}", escape_control(file)),
                    _ => "native".to_owned(),
                };
                out.push_str(&format!(
                    "    {} = {}  ({from})\n",
                    escape_control(&line.key),
                    escape_control(&line.value)
                ));
            }
        }
        if let Some(file) = &project.native_file {
            out.push_str(&format!("  native_file  {}\n", escape_control(file)));
        }
        if let Some(config) = &project.config {
            out.push_str(&format!("  config   {}\n", escape_control(&config.path)));
            out.push_str(&format!("  digest   sha256:{}\n", config.digest));
        }
        for file in &project.ignored {
            out.push_str(&format!(
                "  ignored  {}: the tool reads the rendered config in place of it\n",
                escape_control(file)
            ));
        }
    }
    out
}

fn explain(options: &Options<'_>, today: Option<Date>) -> Result<(), ExitCode> {
    let now = clock(today)?;
    let (text, loaded) = load_everything(now)?;
    if !loaded.model.capabilities.contains_key(options.capability) {
        let known: Vec<&str> = loaded
            .model
            .capabilities
            .keys()
            .map(String::as_str)
            .collect();
        let diagnostic = Diagnostic::new(
            codes::CAPABILITY_UNKNOWN,
            unknown_capability(options.capability, &known),
            "`explain engine` takes a capability that a layer in `extends` defines (`capabilities/<name>.toml`)",
            "fix the name, or add the layer that defines the capability",
            None,
        );
        return Err(fail(CONTRACT_FILE, &text, &[diagnostic], EXIT_CONTRACT));
    }
    let (_, workspace) = load_model(&loaded.contract, &text)?;
    check_projects(&workspace, options.projects)?;
    let root = Path::new(".");
    let specs = crate::engine_tasks::specs(
        &loaded.model,
        &loaded.engine_sources,
        &loaded.contract,
        &workspace,
        Some(now),
        root,
    );
    let mut projects = Vec::new();
    let mut failed = false;
    for spec in specs.iter().filter(|spec| {
        spec.capability == options.capability
            && (options.projects.is_empty() || options.projects.contains(&spec.project.as_str()))
    }) {
        match &spec.outcome {
            Ok(task) => projects.push(project_report(&loaded.contract, root, &spec.project, task)),
            Err(error) => {
                failed = true;
                crate::print::stderr(&error.render());
            }
        }
    }
    if failed {
        return Err(ExitCode::from(1));
    }
    let explanation = EngineExplanation::new(options.capability, projects);
    match options.format {
        Format::Text => crate::print::stdout(&text_of(&explanation)),
        Format::Json => crate::print::stdout(&explanation.to_json()),
    }
    Ok(())
}

/// A project named on the command line must be one of the workspace.
fn check_projects(workspace: &Workspace, wanted: &[&str]) -> Result<(), ExitCode> {
    for name in wanted {
        if !workspace.projects.iter().any(|p| p.id == *name) {
            let ids: Vec<&str> = workspace.projects.iter().map(|p| p.id.as_str()).collect();
            say(&format!(
                "error: there is no project `{}`; the projects are: {}",
                escape_control(name),
                ids.join(", ")
            ));
            return Err(ExitCode::from(1));
        }
    }
    Ok(())
}
