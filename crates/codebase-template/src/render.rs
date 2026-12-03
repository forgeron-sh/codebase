//! Rendering and composition (design/04 sections 3, 4 and 7): the layers apply in order, each
//! file is rendered with the answers, and the files that several layers produce are composed
//! by the rules of the table of section 4.

use std::collections::BTreeMap;

use minijinja::Value;
use regex::Regex;

use crate::answers::{Answer, Answers, resolve_questions};
use crate::engine::Engine;
use crate::error::{Result, TemplateError, codes};
use crate::layer::{Layer, Ownership, PatchFormat, PatchSpec};
use crate::patch;
use crate::regions::{Region, merge_regions};

/// A key that a layer patched into a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchRecord {
    pub layer: String,
    /// The dotted key path.
    pub key: String,
    /// The format of the patched file.
    pub format: PatchFormat,
}

/// A file of the new repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFile {
    pub content: Vec<u8>,
    pub ownership: Ownership,
    /// The layers that produced the file, in order (the patching layers are in `patches`).
    pub layers: Vec<String>,
    pub patches: Vec<PatchRecord>,
    /// For a file of `regions` ownership: the regions, one per layer, that were merged into
    /// `content`. They let `codebase new --into-existing` merge into a file that exists.
    pub regions: Vec<Region>,
}

/// The files of a rendered set of layers, by path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rendered {
    pub files: BTreeMap<String, GeneratedFile>,
}

/// A line that a kind template adds to an existing file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insert {
    pub file: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub line: String,
}

/// What `codebase add` renders for a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindOutput {
    /// The directory of the project, relative to the root.
    pub dir: String,
    /// The files of the project, by path from the root.
    pub files: BTreeMap<String, GeneratedFile>,
    pub inserts: Vec<Insert>,
    /// What the project was made with: the answers to the questions of the kind and the other
    /// values the caller gave (such as `lang`), to record so that the template can be re-run.
    pub answers: BTreeMap<String, Answer>,
}

/// The files whose layers each write a block, whatever they declare (design/04 section 4).
const LINE_SET_FILES: [&str; 4] = [
    ".gitignore",
    ".gitattributes",
    ".editorconfig",
    "CODEOWNERS",
];

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

struct Producer {
    layer: String,
    content: Vec<u8>,
    ownership: Ownership,
    over: bool,
    patches: Vec<PatchSpec>,
    region: Option<Region>,
}

fn utf8(path: &str, bytes: &[u8]) -> Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(|_| {
        TemplateError::new(
            codes::RENDER,
            format!("`{path}` is not UTF-8 text"),
            "templates, merged files and patched files are text",
            "save the file as UTF-8",
        )
    })
}

/// The region a layer writes in a merged file, when the file is one.
fn region_of(
    path: &str,
    layer: &str,
    declared: Option<Ownership>,
    content: &[u8],
) -> Result<Option<Region>> {
    let name = basename(path);
    if declared.is_some_and(|o| o != Ownership::Regions) {
        return Ok(None);
    }
    if LINE_SET_FILES.contains(&name) {
        return Ok(Some(Region::lineset(layer, &utf8(path, content)?)));
    }
    if name == "AGENTS.md" || declared == Some(Ownership::Regions) {
        let stem = name.split('.').next().unwrap_or(name).to_lowercase();
        return Ok(Some(Region::html(
            &format!("{stem}/{layer}"),
            &utf8(path, content)?,
        )));
    }
    Ok(None)
}

fn produce(
    layer: &Layer,
    answers: &Answers,
    lists: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<(String, Producer)>> {
    let engine = Engine::for_layer(layer);
    let mut extra = BTreeMap::from([("_layer".to_owned(), Value::from(layer.name()))]);
    for (name, items) in lists {
        extra.insert(name.clone(), Value::from(items.clone()));
    }
    let context = answers.context(&extra);
    let mut out = Vec::new();
    for file in layer.produced()? {
        let decl = layer.declaration(&file.path);
        if let Some(when) = decl.and_then(|d| d.when.as_deref())
            && !engine.truthy(when, &context)?
        {
            continue;
        }
        let bytes = layer.tree().get(&file.source).cloned().unwrap_or_default();
        let content = if file.template {
            let text = utf8(&file.source, &bytes)?;
            engine.render(&file.source, &text, &context)?.into_bytes()
        } else {
            bytes
        };
        let declared = decl.and_then(|d| d.ownership);
        let region = region_of(&file.path, layer.name(), declared, &content)?;
        let ownership = if region.is_some() {
            Ownership::Regions
        } else {
            declared.unwrap_or(Ownership::Managed)
        };
        out.push((
            file.path,
            Producer {
                layer: layer.name().to_owned(),
                content,
                ownership,
                over: decl.is_some_and(|d| d.r#override),
                patches: decl.map(|d| d.patches.clone()).unwrap_or_default(),
                region,
            },
        ));
    }
    Ok(out)
}

fn conflict(path: &str, first: &str, second: &str) -> TemplateError {
    TemplateError::new(
        codes::MANAGED_CONFLICT,
        format!("layers `{first}` and `{second}` both produce `{path}`"),
        "a file that two layers produce is an error unless the later layer declares that it replaces the earlier one (design/04 section 4)",
        format!(
            "in layer `{second}`, declare `[files.\"{path}\"]` with `override = true`, or stop producing the file in one of the layers"
        ),
    )
}

fn compose(path: &str, producers: Vec<Producer>) -> Result<GeneratedFile> {
    let (patchers, bases): (Vec<Producer>, Vec<Producer>) =
        producers.into_iter().partition(|p| !p.patches.is_empty());
    let mut file = if bases.iter().all(|p| p.region.is_some()) && !bases.is_empty() {
        let regions: Vec<Region> = bases.iter().filter_map(|p| p.region.clone()).collect();
        GeneratedFile {
            content: merge_regions(None, &regions).into_bytes(),
            ownership: Ownership::Regions,
            layers: bases.iter().map(|p| p.layer.clone()).collect(),
            patches: Vec::new(),
            regions,
        }
    } else {
        let mut winner: Option<Producer> = None;
        for next in bases {
            winner = match winner {
                None => Some(next),
                Some(_) if next.over && next.region.is_none() => Some(next),
                Some(current) => return Err(conflict(path, &current.layer, &next.layer)),
            };
        }
        match winner {
            Some(winner) => GeneratedFile {
                content: winner.content,
                ownership: winner.ownership,
                layers: vec![winner.layer],
                patches: Vec::new(),
                regions: Vec::new(),
            },
            None => GeneratedFile {
                content: Vec::new(),
                ownership: Ownership::Patch,
                layers: Vec::new(),
                patches: Vec::new(),
                regions: Vec::new(),
            },
        }
    };
    let produced_by_a_base = !file.layers.is_empty();
    let mut current: Option<String> = if produced_by_a_base {
        Some(utf8(path, &file.content)?)
    } else {
        None
    };
    for patcher in patchers {
        let patch_text = utf8(path, &patcher.content)?;
        for spec in &patcher.patches {
            let patched = patch::apply(path, spec, current.as_deref(), &patch_text)?;
            current = Some(patched);
            file.patches.push(PatchRecord {
                layer: patcher.layer.clone(),
                key: spec.key().to_owned(),
                format: spec.format(),
            });
        }
        if !produced_by_a_base && !file.layers.contains(&patcher.layer) {
            file.layers.push(patcher.layer);
        }
    }
    if let Some(text) = current {
        file.content = text.into_bytes();
    }
    Ok(file)
}

/// Renders the layers, in order, with the answers.
///
/// # Errors
///
/// A template does not render, two layers produce the same file and neither may win
/// (`CBK-0404`), or a patch cannot be applied.
pub fn render(layers: &[Layer], answers: &Answers) -> Result<Rendered> {
    render_with(layers, answers, &BTreeMap::new())
}

/// [`render`] with lists of strings that the file templates can read besides the answers, such
/// as `extends` (the sources of the layers, which only the caller knows). They are not
/// answers: they are not recorded, and a render that needs one is given the same list again.
///
/// # Errors
///
/// As [`render`].
pub fn render_with(
    layers: &[Layer],
    answers: &Answers,
    lists: &BTreeMap<String, Vec<String>>,
) -> Result<Rendered> {
    let mut by_path: BTreeMap<String, Vec<Producer>> = BTreeMap::new();
    for layer in layers {
        for (path, producer) in produce(layer, answers, lists)? {
            by_path.entry(path).or_default().push(producer);
        }
    }
    let mut files = BTreeMap::new();
    for (path, producers) in by_path {
        let file = compose(&path, producers)?;
        files.insert(path, file);
    }
    Ok(Rendered { files })
}

fn bad_name(name: &str) -> TemplateError {
    TemplateError::new(
        codes::QUESTION,
        format!("`{name}` is not an acceptable project name"),
        "a project name is a lowercase word with digits and dashes, because it becomes a directory and a package name",
        "use a name like `core` or `ui-kit`",
    )
}

/// Renders the kind template `kind` of `layer` for a project called `name`.
///
/// `extra` holds the answers of the kind's own questions and other values for the templates
/// (such as `lang`).
///
/// # Errors
///
/// The layer has no such kind, the name is not acceptable, or a template does not render.
pub fn render_kind(
    layer: &Layer,
    kind: &str,
    name: &str,
    answers: &Answers,
    extra: &BTreeMap<String, String>,
) -> Result<KindOutput> {
    let spec = layer.kind(kind).ok_or_else(|| {
        TemplateError::new(
            codes::UNKNOWN_KIND,
            format!("layer `{}` defines no kind `{kind}`", layer.name()),
            "`codebase add` renders the kind template of the layer that defines the kind",
            format!(
                "the kinds of `{}` are: {}",
                layer.name(),
                layer.kind_names().join(", ")
            ),
        )
    })?;
    if !Regex::new("^[a-z][a-z0-9-]*$").is_ok_and(|re| re.is_match(name)) {
        return Err(bad_name(name));
    }
    let (asked, plain): (BTreeMap<String, String>, BTreeMap<String, String>) = extra
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .partition(|(key, _)| spec.questions.iter().any(|q| &q.id == key));
    let resolved = resolve_questions(&spec.questions, &asked, &BTreeMap::new(), answers.values())?;
    let mut values: BTreeMap<String, Value> = BTreeMap::new();
    for (key, value) in &plain {
        values.insert(key.clone(), Value::from(value.as_str()));
    }
    for (key, answer) in &resolved {
        values.insert(key.clone(), answer.to_value());
    }
    values.insert("name".to_owned(), Value::from(name));
    values.insert("kind".to_owned(), Value::from(kind));
    values.insert(
        "language".to_owned(),
        Value::from(layer.language().unwrap_or("")),
    );
    values.insert("_layer".to_owned(), Value::from(layer.name()));
    let engine = Engine::for_layer(layer);
    let dir = engine.render(
        &format!("the `dir` of kind `{kind}`"),
        &spec.dir,
        &answers.context(&values),
    )?;
    if dir.is_empty()
        || dir.starts_with('/')
        || dir.contains('\\')
        || dir.split('/').any(|p| p == ".." || p.is_empty())
    {
        return Err(TemplateError::new(
            codes::LAYER,
            format!(
                "the `dir` of kind `{kind}` renders to `{dir}`, which is not a relative path inside the repository"
            ),
            "a project lives in a directory of the repository",
            "write a relative path such as `packages/{{ name }}`",
        ));
    }
    values.insert("dir".to_owned(), Value::from(dir.as_str()));
    let context = answers.context(&values);
    let mut files = BTreeMap::new();
    for file in layer.produced_under(&format!("kinds/{kind}/files/"))? {
        let bytes = layer.tree().get(&file.source).cloned().unwrap_or_default();
        let content = if file.template {
            engine
                .render(&file.source, &utf8(&file.source, &bytes)?, &context)?
                .into_bytes()
        } else {
            bytes
        };
        files.insert(
            format!("{dir}/{}", file.path),
            GeneratedFile {
                content,
                ownership: Ownership::Seeded,
                layers: vec![layer.name().to_owned()],
                patches: Vec::new(),
                regions: Vec::new(),
            },
        );
    }
    let mut inserts = Vec::new();
    for insert in &spec.inserts {
        inserts.push(Insert {
            file: insert.file.clone(),
            before: insert.before.clone(),
            after: insert.after.clone(),
            line: engine.render(
                &format!("an `insert` of kind `{kind}`"),
                &insert.line,
                &context,
            )?,
        });
    }
    let mut recorded: BTreeMap<String, Answer> = plain
        .iter()
        .map(|(key, value)| (key.clone(), Answer::Str(value.clone())))
        .collect();
    recorded.extend(resolved);
    Ok(KindOutput {
        dir,
        files,
        inserts,
        answers: recorded,
    })
}

/// Adds the line of `insert` to `text`: before or after the marker line, or at the end when
/// the marker is not there. A line that is already present is not added again.
#[must_use]
pub fn apply_insert(text: &str, insert: &Insert) -> String {
    let strip = |line: &str| line.trim_end_matches(['\n', '\r']).to_owned();
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    if lines.iter().any(|line| strip(line) == insert.line) {
        return text.to_owned();
    }
    let marker = insert.before.as_ref().or(insert.after.as_ref());
    let position = marker.and_then(|marker| lines.iter().position(|line| &strip(line) == marker));
    let new_line = format!("{}\n", insert.line);
    match position {
        Some(index) if insert.before.is_some() => lines.insert(index, new_line),
        Some(index) => {
            if let Some(line) = lines.get_mut(index)
                && !line.ends_with('\n')
            {
                line.push('\n');
            }
            lines.insert(index + 1, new_line);
        }
        None => {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push('\n');
            }
            lines.push(new_line);
        }
    }
    lines.concat()
}
