//! The tasks the engines of the required capabilities make (MIS-0098, `docs/capabilities.md`,
//! `docs/plan.md`). For each project and each capability its kind requires whose engine
//! resolves, an engine whose `check` table runs over the project is a task named after the
//! capability. The plan adds them where it resolves tasks; nothing here installs or runs a
//! tool, and nothing is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use codebase_cache::key::Sum;
use codebase_contract::{
    CapabilityChoice, CapabilityModel, Contract, Date, EngineFile, FilesMode, Levels, Mode, Status,
    resolve,
};
use codebase_model::Workspace;
use codebase_plan::{EngineInfo, EngineSpec, EngineTask, Error, Origin, codes};
use serde_json::{Map, Value};

use crate::extends::LayerFile;

/// An engine file as the merge of the layers left it: the one of the last layer that has it.
#[derive(Clone, Debug)]
pub(crate) struct EngineSource {
    pub(crate) layer: String,
    pub(crate) path: String,
    pub(crate) text: String,
}

/// The engine files of `files`, by engine name, a later layer replacing an earlier one.
pub(crate) fn engine_sources(files: &[LayerFile]) -> BTreeMap<String, EngineSource> {
    let mut out = BTreeMap::new();
    for file in files.iter().filter(|f| f.path.starts_with("engines/")) {
        let name = file
            .path
            .rsplit('/')
            .next()
            .and_then(|n| n.strip_suffix(".toml"))
            .unwrap_or(&file.path);
        out.insert(
            name.to_owned(),
            EngineSource {
                layer: file.layer.clone(),
                path: file.path.clone(),
                text: file.text.clone(),
            },
        );
    }
    out
}

/// The 1-based line of the first key `key` of a TOML text, 1 when it is not found.
fn line_of(text: &str, key: &str) -> u32 {
    let found = text.lines().position(|line| {
        let line = line.trim_start();
        line.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    });
    u32::try_from(found.map_or(0, |index| index + 1).max(1)).unwrap_or(1)
}

/// The entries of `[toolchain]` an engine may name as its `tool`: the fixed ones that are
/// written, and the tools of `[toolchain.tools]`.
fn toolchain_entries(contract: &Contract) -> BTreeSet<String> {
    let mut entries = BTreeSet::new();
    if let Some(toolchain) = &contract.toolchain {
        for (name, entry) in [
            ("node", &toolchain.node),
            ("bun", &toolchain.bun),
            ("rust", &toolchain.rust),
            ("go", &toolchain.go),
            ("python", &toolchain.python),
        ] {
            if entry.is_some() {
                entries.insert(name.to_owned());
            }
        }
        entries.extend(toolchain.tools.keys().cloned());
    }
    entries
}

/// Whether the template holds a `{config}` that is not a literal brace pair.
fn asks_for_config(template: &str) -> bool {
    template.replace("{{", "").contains("{config}")
}

/// The template with `{project}` and `{files}` filled and the doubled braces made single.
fn render(template: &str, project: &str, files: &str) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                for next in chars.by_ref() {
                    if next == '}' {
                        break;
                    }
                    name.push(next);
                }
                match name.as_str() {
                    "project" => out.push_str(project),
                    "files" => out.push_str(files),
                    other => {
                        out.push('{');
                        out.push_str(other);
                        out.push('}');
                    }
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The settings of a capability for a project: the repository's table, then the kind's, then
/// the project's, each key replaced by the later table's.
#[derive(Default)]
struct Settings {
    settings: BTreeMap<String, Value>,
    native: BTreeMap<String, Value>,
    native_file: Option<String>,
}

impl Settings {
    fn overlay(&mut self, choice: &CapabilityChoice) {
        self.settings
            .extend(choice.settings.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.native
            .extend(choice.native.iter().map(|(k, v)| (k.clone(), v.clone())));
        if choice.native_file.is_some() {
            self.native_file.clone_from(&choice.native_file);
        }
    }

    /// The SHA-256 of the canonical JSON of the settings (keys sorted, the bytes of
    /// `native_file` digested); of nothing at all when there are none.
    fn digest(&self, root: &Path) -> Sum {
        if self.settings.is_empty() && self.native.is_empty() && self.native_file.is_none() {
            return Sum::of(b"");
        }
        let mut object = Map::new();
        object.insert("settings".to_owned(), to_object(&self.settings));
        object.insert("native".to_owned(), to_object(&self.native));
        if let Some(file) = &self.native_file {
            let bytes = std::fs::read(root.join(file)).ok();
            let mut entry = Map::new();
            entry.insert("path".to_owned(), Value::String(file.clone()));
            entry.insert(
                "sha256".to_owned(),
                bytes.map_or(Value::Null, |b| Value::String(Sum::of(&b).hex())),
            );
            object.insert("native_file".to_owned(), Value::Object(entry));
        }
        Sum::of(Value::Object(object).to_string().as_bytes())
    }
}

fn to_object(map: &BTreeMap<String, Value>) -> Value {
    Value::Object(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn origin(source: &EngineSource, key: &str) -> Origin {
    Origin {
        file: source.path.clone(),
        layer: Some(source.layer.clone()),
        line: line_of(&source.text, key),
    }
}

/// The engine tasks of the repository: one entry per project and required capability whose
/// engine resolves and has a `check` table over the project.
pub(crate) fn specs(
    model: &CapabilityModel,
    sources: &BTreeMap<String, EngineSource>,
    contract: &Contract,
    workspace: &Workspace,
    today: Option<Date>,
    root: &Path,
) -> Vec<EngineSpec> {
    let entries = toolchain_entries(contract);
    let mut out = Vec::new();
    for project in &workspace.projects {
        let kind = project
            .kind
            .as_deref()
            .and_then(|name| contract.kinds.get(name).map(|k| (name, k)));
        let Some((_, kind)) = kind else { continue };
        let required: BTreeSet<&str> = kind
            .requires_capabilities
            .iter()
            .map(String::as_str)
            .collect();
        for capability in required {
            let own = contract
                .project
                .get(&project.id)
                .and_then(|over| over.capabilities.get(capability));
            let levels = Levels {
                project: own,
                kind: kind.capabilities.get(capability),
                repository: contract.capabilities.get(capability),
                layers: Vec::new(),
            };
            let resolution = resolve(capability, model, &levels, today);
            if resolution.status != Status::Ok {
                continue;
            }
            let Some(name) = resolution.engine.as_deref() else {
                continue;
            };
            let (Some(engine), Some(source)) = (model.engines.get(name), sources.get(name)) else {
                continue;
            };
            let Some(table) = engine
                .tables
                .get(capability)
                .and_then(|modes| modes.get(&Mode::Check))
            else {
                continue;
            };
            if !matches!(table.files, None | Some(FilesMode::Project)) {
                continue;
            }
            let mut settings = Settings::default();
            if let Some(choice) = contract.capabilities.get(capability) {
                settings.overlay(choice);
            }
            if let Some(choice) = kind.capabilities.get(capability) {
                settings.overlay(choice);
            }
            if let Some(choice) = own {
                settings.overlay(&CapabilityChoice {
                    settings: choice.settings.clone(),
                    native: choice.native.clone(),
                    native_file: choice.native_file.clone(),
                    ..CapabilityChoice::default()
                });
            }
            out.push(EngineSpec {
                project: project.id.clone(),
                capability: capability.to_owned(),
                outcome: one(
                    &project.id,
                    capability,
                    engine,
                    source,
                    table,
                    &entries,
                    &settings,
                    root,
                ),
            });
        }
    }
    out
}

#[expect(
    clippy::too_many_arguments,
    clippy::result_large_err,
    reason = "the plan's own error type is what `EngineSpec` holds"
)]
fn one(
    project: &str,
    capability: &str,
    engine: &EngineFile,
    source: &EngineSource,
    table: &codebase_contract::ModeTable,
    entries: &BTreeSet<String>,
    settings: &Settings,
    root: &Path,
) -> Result<EngineTask, Error> {
    let name = &engine.engine;
    if !entries.contains(&engine.tool) {
        let have: Vec<&str> = entries.iter().map(String::as_str).collect();
        return Err(Error::new(
            codes::TOOL_NOT_IN_TOOLCHAIN,
            format!(
                "the engine `{name}` of `{capability}` runs with the tool `{}`, which `[toolchain]` does not hold",
                engine.tool
            ),
            format!(
                "the toolchain has {}",
                if have.is_empty() {
                    "no entry".to_owned()
                } else {
                    format!("the entries {}", have.join(", "))
                }
            ),
            format!(
                "add `{}` to `[toolchain]` or to `[toolchain.tools]`, or choose another engine for `{capability}`",
                engine.tool
            ),
            Some(origin(source, "tool")),
        ));
    }
    if asks_for_config(&table.run) {
        return Err(Error::new(
            codes::CONFIG_NOT_RENDERED,
            format!("the engine `{name}` runs `{capability}` with `{{config}}`"),
            "rendering the settings into a config file is not done yet (MIS-0100)",
            "choose an engine whose command needs no `{config}`",
            Some(origin(source, "run")),
        ));
    }
    if let Some(parser) = table.parse.as_deref()
        && let Some(problem) =
            codebase_diagnostic::named::check_options(parser, &table.parse_options)
    {
        let pattern = table
            .parse_options
            .get("pattern")
            .cloned()
            .unwrap_or_default();
        return Err(Error::new(
            codes::BAD_PATTERN,
            format!(
                "the engine `{name}` reads the output of `{capability}` with the pattern `{pattern}`: {problem}"
            ),
            "the pattern of a `regex` adapter is compiled when the task is made, not when it runs",
            "write a valid regex with the named groups `path`, `line` and `message`",
            Some(origin(source, "parse_options")),
        ));
    }
    let run = render(&table.run, project, ".");
    let pass = if engine.tool == "rust" {
        vec!["CARGO_HOME".to_owned(), "RUSTUP_HOME".to_owned()]
    } else {
        Vec::new()
    };
    Ok(EngineTask {
        run,
        inputs: engine.selects.clone(),
        pass,
        origin: origin(source, "run"),
        info: EngineInfo {
            capability: capability.to_owned(),
            engine: name.clone(),
            mode: "check".to_owned(),
            tool: engine.tool.clone(),
            parse: table.parse.clone(),
            parse_options: table.parse_options.clone(),
            file_digest: Sum::of(source.text.as_bytes()).hex(),
            settings_digest: settings.digest(root).hex(),
        },
    })
}
