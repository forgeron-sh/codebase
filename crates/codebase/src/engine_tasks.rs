//! The tasks the engines of the required capabilities make (MIS-0098, `docs/capabilities.md`,
//! `docs/plan.md`). For each project and each capability its kind requires whose engine
//! resolves, an engine whose `check` table runs over the project is a task named after the
//! capability. The plan adds them where it resolves tasks; nothing here installs or runs a
//! tool, and nothing is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use codebase_cache::key::Sum;
use codebase_contract::{
    CapabilityChoice, CapabilityModel, Contract, Date, EngineFile, FilesMode, Levels, Mode,
    RENDERERS, RenderError, Status, resolve, syntax,
};
use codebase_model::Workspace;
use codebase_plan::{EngineConfig, EngineInfo, EngineSpec, EngineTask, Error, Origin, codes};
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

/// The template with `{project}`, `{files}` and `{config}` filled and the doubled braces made
/// single. A `{config}` with no path to give is left as it is.
fn render(template: &str, project: &str, files: &str, config: Option<&str>) -> String {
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
                    "config" if config.is_some() => out.push_str(config.unwrap_or_default()),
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
    let config = match engine.config.as_ref() {
        Some(table_config) => Some(rendered_config(
            project,
            capability,
            engine,
            source,
            &table_config.render,
            settings,
            root,
        )?),
        None => None,
    };
    if config.is_none() && asks_for_config(&table.run) {
        return Err(Error::new(
            codes::CONFIG_NOT_RENDERED,
            format!("the engine `{name}` runs `{capability}` with `{{config}}`"),
            "the adapter names no `[config] render`, so no config is rendered for it",
            format!(
                "add `[config] render` to the engine file (the renderers are {}), or take `{{config}}` out of the command",
                RENDERERS.join(", ")
            ),
            Some(origin(source, "run")),
        ));
    }
    let config_arg = config
        .as_ref()
        .map(|config| relative_to_project(project, &config.path));
    if let Some(argument) = &config_arg
        && let Some(bad) = argument.chars().find(|c| !shell_safe(*c))
    {
        return Err(Error::new(
            codes::CONFIG_NOT_RENDERED,
            format!(
                "the path of the config of `{capability}` for `{project}`, `{argument}`, has the character `{}`",
                bad.escape_default()
            ),
            "the path is written into a command that a shell reads",
            "rename the directory of the project to letters, digits and `._-+@=,:~%`",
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
            "write a valid regex with the named group `path` and a group `message` (or the option `message`)",
            Some(origin(source, "parse_options")),
        ));
    }
    let run = render(&table.run, project, ".", config_arg.as_deref());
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
            config,
        },
    })
}

/// The characters a path may have to be written into a command: the ones no shell reads.
fn shell_safe(c: char) -> bool {
    c.is_alphanumeric() || "._-+@=,:~%/ ".contains(c)
}

/// The path from the directory of the project to a path from the root of the repository.
fn relative_to_project(project: &str, path: &str) -> String {
    let depth = project
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .count();
    format!("{}{path}", "../".repeat(depth))
}

/// The most a `native_file` may hold: a config of a tool is a few lines.
const NATIVE_FILE_LIMIT: u64 = 1 << 20;

/// The text of the `native_file` `path`, a path from the root of the repository: relative, with
/// no `..`, and, once the links are followed, still inside the root. A problem is a sentence for
/// CBK-0668.
fn read_native_file(root: &Path, path: &str) -> Result<String, String> {
    let relative = Path::new(path);
    if path.is_empty() {
        return Err("is empty".to_owned());
    }
    if relative.is_absolute() || path.starts_with('/') || path.starts_with('\\') {
        return Err("is an absolute path, and a native file is inside the repository".to_owned());
    }
    if relative.components().any(|part| {
        !matches!(
            part,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    }) {
        return Err("leaves the repository (a `..`, a drive or a root in the path)".to_owned());
    }
    let inside = root.canonicalize().map_err(|error| {
        format!("cannot be placed: the root of the repository is unreadable ({error})")
    })?;
    let found = root.join(relative).canonicalize().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "does not exist".to_owned()
        } else {
            format!("cannot be read: {error}")
        }
    })?;
    if !found.starts_with(&inside) {
        return Err("is a link that leaves the repository".to_owned());
    }
    let metadata = std::fs::metadata(&found).map_err(|error| format!("cannot be read: {error}"))?;
    if !metadata.is_file() {
        return Err("cannot be read: it is not a file".to_owned());
    }
    if metadata.len() > NATIVE_FILE_LIMIT {
        return Err(format!(
            "is larger than {NATIVE_FILE_LIMIT} bytes, which no config of a tool is"
        ));
    }
    let bytes = std::fs::read(&found).map_err(|error| format!("cannot be read: {error}"))?;
    String::from_utf8(bytes).map_err(|_| "is not UTF-8 text".to_owned())
}

/// The config of `capability` for `project`, rendered by `renderer`; every problem of the
/// settings is found here, when the task is made.
#[expect(
    clippy::result_large_err,
    reason = "the plan's own error type is what `EngineSpec` holds"
)]
fn rendered_config(
    project: &str,
    capability: &str,
    engine: &EngineFile,
    source: &EngineSource,
    renderer: &str,
    settings: &Settings,
    root: &Path,
) -> Result<EngineConfig, Error> {
    let name = &engine.engine;
    let file_error = |problem: String| {
        let path = settings.native_file.as_deref().unwrap_or_default();
        Error::new(
            codes::NATIVE_FILE,
            format!("the `native_file` `{path}` of `{capability}` for `{project}` {problem}"),
            "a native file is read when the task is made: a file inside the repository, in the syntax of the config of the engine",
            "write a path from the root of the repository, to a file of the syntax of the engine's own config",
            None,
        )
    };
    let text = match settings.native_file.as_deref() {
        Some(path) => Some((path, read_native_file(root, path).map_err(&file_error)?)),
        None => None,
    };
    let rendering = codebase_contract::render(
        renderer,
        capability,
        &settings.settings,
        &settings.native,
        text.as_ref().map(|(path, text)| (*path, text.as_str())),
    )
    .map_err(|error| match error {
        RenderError::UnknownRenderer { name: wanted } => Error::new(
            codes::CONFIG_NOT_RENDERED,
            format!("the engine `{name}` names the renderer `{wanted}`"),
            format!("Codebase has the renderers {}", RENDERERS.join(", ")),
            "write one of them in `[config] render` of the engine file",
            Some(origin(source, "config")),
        ),
        RenderError::UnknownSetting {
            capability: of,
            setting,
            closest,
            known,
        } => Error::new(
            codes::SETTING_UNKNOWN,
            format!("the setting `{setting}` is not in the vocabulary of `{of}` (project `{project}`)"),
            if known.is_empty() {
                format!("`{of}` has no common settings yet")
            } else {
                format!("the settings of `{of}` are {}", known.join(", "))
            },
            match closest {
                Some(near) => format!(
                    "write `{near}`, or put the engine's own setting in `native`"
                ),
                None => "remove it, or put the engine's own setting in `native`".to_owned(),
            },
            None,
        ),
        RenderError::BadValue {
            setting,
            expected,
            found,
        } => Error::new(
            codes::SETTING_UNKNOWN,
            format!("the setting `{setting}` of `{capability}` is {found} (project `{project}`)"),
            format!("it must be {expected}"),
            "write a value it accepts, or put the engine's own setting in `native`",
            None,
        ),
        RenderError::Untranslatable {
            renderer: by,
            setting,
            translated,
        } => Error::new(
            codes::SETTING_NOT_TRANSLATED,
            format!(
                "the renderer `{by}` of the engine `{name}` cannot translate the setting `{setting}` of `{capability}` (project `{project}`)"
            ),
            format!("`{by}` translates {}", translated.join(", ")),
            format!(
                "remove `{setting}`, choose an engine that has it, or put the engine's own setting in `native`"
            ),
            None,
        ),
        RenderError::UntranslatableValue {
            renderer: by,
            setting,
            value,
            accepted,
        } => Error::new(
            codes::SETTING_NOT_TRANSLATED,
            format!(
                "the renderer `{by}` of the engine `{name}` cannot translate the value {value} of the setting `{setting}` of `{capability}` (project `{project}`)"
            ),
            format!(
                "`{by}` translates `{setting}` only as {}",
                accepted
                    .iter()
                    .map(|word| format!("\"{word}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "write one of those values, choose an engine that has {value} for `{setting}`, or put the engine's own setting in `native`"
            ),
            None,
        ),
        RenderError::Twice { key, first, second } => Error::new(
            codes::SETTING_TWICE,
            format!(
                "the key `{key}` of the config of `{name}` is set twice for `{capability}` (project `{project}`)"
            ),
            format!("it is set by {first} and by {second}"),
            "set it in one place",
            None,
        ),
        RenderError::NativeValue { key } => Error::new(
            codes::SETTING_UNKNOWN,
            format!("the value of `native.{key}` of `{capability}` cannot be written as {} (project `{project}`)", syntax(renderer)),
            format!("a native value is passed to the engine as {}", syntax(renderer)),
            "write a string, a number, a boolean, an array or a table",
            None,
        ),
        RenderError::NativeFileSyntax { path: _, problem } => file_error(format!(
            "is not in the syntax of the config of `{name}` ({}): {problem}",
            syntax(renderer)
        )),
    })?;
    let digest = Sum::of(&rendering.bytes).hex();
    Ok(EngineConfig {
        renderer: renderer.to_owned(),
        path: format!(".codebase/engines/{name}/{digest}/{}", rendering.file_name),
        digest,
        bytes: rendering.bytes,
        translated: rendering.translated,
        native: rendering.native,
        native_file: settings
            .native_file
            .clone()
            .map(|path| (path, rendering.native_file)),
    })
}
