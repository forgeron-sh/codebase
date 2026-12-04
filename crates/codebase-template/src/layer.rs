//! A layer: a directory with `layer.toml`, `files/` that is rendered into the repository root,
//! and `kinds/<kind>/files/` that `codebase add` renders into a project (design/04 section 3).
//!
//! The layer is read once into memory ([`Layer::load`]); rendering never touches the disk, so
//! a layer from a directory, from git or from a test behaves the same.

use std::collections::BTreeMap;
use std::sync::Arc;

use codebase_model::FileSource;
use regex::Regex;
use serde::Deserialize;

use crate::digest::sha256_hex;
use crate::error::{Result, TemplateError, codes};
use crate::migration::{Migration, load_all};

/// How a generated file is owned (design/04 section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ownership {
    /// Codebase owns the whole file.
    Managed,
    /// Codebase owns marked regions of the file.
    Regions,
    /// Created once, then the user's.
    Seeded,
    /// Codebase owns keys inside a native file.
    Patch,
}

impl Ownership {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::Regions => "regions",
            Self::Seeded => "seeded",
            Self::Patch => "patch",
        }
    }

    /// The ownership named `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "managed" => Some(Self::Managed),
            "regions" => Some(Self::Regions),
            "seeded" => Some(Self::Seeded),
            "patch" => Some(Self::Patch),
            _ => None,
        }
    }
}

/// The kind of value a question takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionKind {
    Str,
    Choice,
    Bool,
    Int,
    /// A path, or nothing (`path?`).
    OptPath,
}

/// A question of a layer or of a kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub kind: QuestionKind,
    /// A template, rendered with the built-in values and the earlier answers.
    pub default: Option<String>,
    pub choices: Vec<String>,
    /// A regular expression the whole answer must match.
    pub validate: Option<String>,
    pub help: Option<String>,
    /// `false`: answered with its default, never asked.
    pub ask: bool,
}

/// Which way a patch merges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merge {
    /// Tables and objects are merged key by key, arrays are united, scalars replaced.
    Deep,
    /// The subtree is replaced.
    Replace,
}

/// The format of a patched file and the key path inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchTarget {
    Toml(String),
    Json(String),
}

/// The format of a patched file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchFormat {
    Toml,
    Json,
}

/// A `patch` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchSpec {
    pub target: PatchTarget,
    pub merge: Merge,
}

impl PatchSpec {
    /// The format of the patched file.
    #[must_use]
    pub fn format(&self) -> PatchFormat {
        match &self.target {
            PatchTarget::Toml(_) => PatchFormat::Toml,
            PatchTarget::Json(_) => PatchFormat::Json,
        }
    }

    /// The dotted key path.
    #[must_use]
    pub fn key(&self) -> &str {
        match &self.target {
            PatchTarget::Toml(path) | PatchTarget::Json(path) => path,
        }
    }
}

/// What `layer.toml` says about one generated file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDecl {
    pub ownership: Option<Ownership>,
    pub when: Option<String>,
    pub r#override: bool,
    /// The structured patches of the file, one per key path, in the order written: one for
    /// `toml_path` or `json_path`, one per entry of `toml_paths` or `json_paths` (MIS-0043).
    /// Empty when the file is not patched.
    pub patches: Vec<PatchSpec>,
}

/// A line that a kind template adds to a file that already exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertSpec {
    pub file: String,
    pub before: Option<String>,
    pub after: Option<String>,
    /// A template.
    pub line: String,
}

/// A kind template of a layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindSpec {
    /// The directory of a project, a template with `name` and the answers.
    pub dir: String,
    pub questions: Vec<Question>,
    pub inserts: Vec<InsertSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    name: String,
    version: String,
    schema: i64,
    /// Recorded for the update mission; this version does not check it.
    #[serde(default, rename = "requires_codebase")]
    _requires_codebase: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    question: Vec<QuestionDef>,
    #[serde(default)]
    files: BTreeMap<String, FileDef>,
    #[serde(default)]
    kind: BTreeMap<String, KindDef>,
    #[serde(default)]
    render: RenderDef,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionDef {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    default: Option<toml::Value>,
    #[serde(default)]
    choices: Vec<String>,
    validate: Option<String>,
    help: Option<String>,
    ask: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDef {
    ownership: Option<String>,
    when: Option<String>,
    #[serde(default)]
    r#override: bool,
    patch: Option<PatchDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchDef {
    toml_path: Option<String>,
    json_path: Option<String>,
    toml_paths: Option<Vec<String>>,
    json_paths: Option<Vec<String>>,
    merge: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KindDef {
    dir: String,
    #[serde(default)]
    question: Vec<QuestionDef>,
    #[serde(default)]
    insert: Vec<InsertDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InsertDef {
    file: String,
    before: Option<String>,
    after: Option<String>,
    line: String,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderDef {
    #[serde(default)]
    trim_blocks: bool,
    #[serde(default)]
    lstrip_blocks: bool,
}

/// A layer, read into memory.
#[derive(Clone, Debug)]
pub struct Layer {
    name: String,
    version: String,
    language: Option<String>,
    questions: Vec<Question>,
    declarations: BTreeMap<String, FileDecl>,
    kinds: BTreeMap<String, KindSpec>,
    migrations: Vec<Migration>,
    trim_blocks: bool,
    lstrip_blocks: bool,
    tree: Arc<BTreeMap<String, Vec<u8>>>,
}

fn layer_error(what: impl Into<String>, fix: &str) -> TemplateError {
    TemplateError::new(
        codes::LAYER,
        what,
        "a layer is a directory with a valid layer.toml (design/04 section 3)",
        fix,
    )
}

fn question(def: QuestionDef) -> Result<Question> {
    let id = def.id;
    let kind = match def.kind.as_str() {
        "str" => QuestionKind::Str,
        "choice" => QuestionKind::Choice,
        "bool" => QuestionKind::Bool,
        "int" => QuestionKind::Int,
        "path?" => QuestionKind::OptPath,
        other => {
            return Err(layer_error(
                format!("question `{id}` has the unknown type `{other}`"),
                "use `str`, `choice`, `bool`, `int` or `path?`",
            ));
        }
    };
    let default = match def.default {
        None => None,
        Some(toml::Value::String(text)) => Some(text),
        Some(toml::Value::Boolean(value)) => Some(value.to_string()),
        Some(toml::Value::Integer(value)) => Some(value.to_string()),
        Some(
            toml::Value::Float(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_)
            | toml::Value::Table(_),
        ) => {
            return Err(layer_error(
                format!("the default of question `{id}` is not a string, a boolean or an integer"),
                "write the default as a string",
            ));
        }
    };
    if default.is_none() && kind != QuestionKind::OptPath {
        return Err(layer_error(
            format!("question `{id}` has no default"),
            "every question has a default, so that `--defaults` works",
        ));
    }
    if kind == QuestionKind::Choice && def.choices.is_empty() {
        return Err(layer_error(
            format!("question `{id}` is a choice without `choices`"),
            "list the choices",
        ));
    }
    if let Some(pattern) = &def.validate
        && Regex::new(pattern).is_err()
    {
        return Err(layer_error(
            format!("the `validate` of question `{id}` is not a regular expression"),
            "fix the expression",
        ));
    }
    Ok(Question {
        id,
        kind,
        default,
        choices: def.choices,
        validate: def.validate,
        help: def.help,
        ask: def.ask.unwrap_or(true),
    })
}

fn file_decl(path: &str, def: FileDef) -> Result<FileDecl> {
    let declaration = |what: String, fix: &str| {
        TemplateError::new(
            codes::LAYER,
            what,
            "design/04 section 7 defines four ownerships: managed, regions, seeded, patch",
            fix,
        )
    };
    let ownership = match def.ownership.as_deref() {
        None => None,
        Some(text) => Some(Ownership::parse(text).ok_or_else(|| {
            declaration(
                format!("`{path}` has the unknown ownership `{text}`"),
                "use `managed`, `regions`, `seeded` or `patch`",
            )
        })?),
    };
    let patches = match def.patch {
        None => Vec::new(),
        Some(patch) => {
            let merge = match patch.merge.as_deref() {
                None | Some("deep") => Merge::Deep,
                Some("replace") => Merge::Replace,
                Some(other) => {
                    return Err(declaration(
                        format!("the `patch` of `{path}` has the unknown merge `{other}`"),
                        "use `deep` or `replace`",
                    ));
                }
            };
            let targets =
                patch_targets(path, patch).map_err(|(what, fix)| declaration(what, fix))?;
            targets
                .into_iter()
                .map(|target| PatchSpec { target, merge })
                .collect()
        }
    };
    if ownership == Some(Ownership::Patch) && patches.is_empty() {
        return Err(declaration(
            format!("`{path}` is `patch` but has no `patch` table"),
            "write `patch = { toml_path = \"a.b\" }` or `json_path`",
        ));
    }
    if !patches.is_empty() && ownership.is_some_and(|o| o != Ownership::Patch) {
        return Err(declaration(
            format!("`{path}` has a `patch` table and an ownership that is not `patch`"),
            "remove `ownership`, or set it to `patch`",
        ));
    }
    Ok(FileDecl {
        ownership: if patches.is_empty() {
            ownership
        } else {
            Some(Ownership::Patch)
        },
        when: def.when,
        r#override: def.r#override,
        patches,
    })
}

/// The key paths of a `patch` table: exactly one of `toml_path`, `json_path`, `toml_paths` and
/// `json_paths`; a list is not empty, names no key twice, and no key inside another (MIS-0043).
/// The error is the message and the fix.
fn patch_targets(
    path: &str,
    patch: PatchDef,
) -> std::result::Result<Vec<PatchTarget>, (String, &'static str)> {
    let fix = "write `patch = { toml_path = \"a.b\" }`, or `toml_paths = [\"a\", \"b\"]` for several keys";
    let (format, keys) = match (
        patch.toml_path,
        patch.json_path,
        patch.toml_paths,
        patch.json_paths,
    ) {
        (Some(key), None, None, None) => (PatchFormat::Toml, vec![key]),
        (None, Some(key), None, None) => (PatchFormat::Json, vec![key]),
        (None, None, Some(keys), None) => (PatchFormat::Toml, keys),
        (None, None, None, Some(keys)) => (PatchFormat::Json, keys),
        _ => {
            return Err((
                format!(
                    "the `patch` of `{path}` needs exactly one of `toml_path`, `json_path`, `toml_paths` and `json_paths`"
                ),
                fix,
            ));
        }
    };
    if keys.is_empty() {
        return Err((
            format!("the `patch` of `{path}` names no key"),
            "name at least one key path",
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for key in &keys {
        if key.split('.').any(str::is_empty) {
            return Err((
                format!(
                    "the `patch` of `{path}` has the key path `{key}`, which has an empty part"
                ),
                "write a dotted key path such as `a.b`",
            ));
        }
        if seen.contains(&key.as_str()) {
            return Err((
                format!("the `patch` of `{path}` names `{key}` twice"),
                "name each key once",
            ));
        }
        seen.push(key);
    }
    for key in &keys {
        if let Some(outer) = keys.iter().find(|other| {
            key.strip_prefix(other.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        }) {
            return Err((
                format!("the `patch` of `{path}` names `{key}`, which is inside `{outer}`"),
                "name the outer key only: a patch of it covers the keys inside",
            ));
        }
    }
    Ok(keys
        .into_iter()
        .map(|key| match format {
            PatchFormat::Toml => PatchTarget::Toml(key),
            PatchFormat::Json => PatchTarget::Json(key),
        })
        .collect())
}

/// A file of the layer that is rendered into the repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Produced {
    /// The path in the repository, without `.j2`.
    pub path: String,
    /// The path in the layer.
    pub source: String,
    pub template: bool,
}

impl Layer {
    /// Reads a layer: `source` is the layer directory.
    ///
    /// # Errors
    ///
    /// `layer.toml` is missing or invalid, a declaration names no file, or the files cannot
    /// be read.
    pub fn load(source: &dyn FileSource) -> Result<Self> {
        let unreadable = |what: String| {
            TemplateError::new(
                codes::UNREADABLE,
                what,
                "the layer is read into memory before it is rendered",
                "check that the directory is a layer and can be read",
            )
        };
        let mut tree = BTreeMap::new();
        for path in source.files().map_err(|e| unreadable(e.message))? {
            let bytes = source.read(&path).map_err(|e| unreadable(e.message))?;
            tree.insert(path, bytes);
        }
        let manifest_bytes = tree.get("layer.toml").ok_or_else(|| {
            layer_error(
                "the layer has no `layer.toml`",
                "a layer directory starts with a layer.toml that names it",
            )
        })?;
        let text = String::from_utf8(manifest_bytes.clone())
            .map_err(|_| layer_error("`layer.toml` is not UTF-8", "save it as UTF-8"))?;
        let manifest: Manifest = toml::from_str(&text).map_err(|error| {
            let line = error
                .span()
                .map(|span| text.get(..span.start).unwrap_or("").matches('\n').count() + 1);
            layer_error(
                format!(
                    "`layer.toml` is not valid TOML for a layer: {}",
                    error.message()
                ),
                "see design/04 section 3 for the keys",
            )
            .at("layer.toml", &text, line)
        })?;
        if manifest.schema != 1 {
            return Err(layer_error(
                format!(
                    "`layer.toml` has `schema = {}`, this version reads schema 1",
                    manifest.schema
                ),
                "upgrade codebase, or set `schema = 1`",
            ));
        }
        let name_ok = Regex::new("^[a-z][a-z0-9-]*$").is_ok_and(|re| re.is_match(&manifest.name));
        if !name_ok {
            return Err(layer_error(
                format!(
                    "the layer name `{}` is not a lowercase word with dashes",
                    manifest.name
                ),
                "name the layer like `base` or `forgeron-tools`",
            ));
        }
        let mut questions = Vec::new();
        for def in manifest.question {
            questions.push(question(def)?);
        }
        let mut declarations = BTreeMap::new();
        for (path, def) in manifest.files {
            declarations.insert(path.clone(), file_decl(&path, def)?);
        }
        let mut kinds = BTreeMap::new();
        for (name, def) in manifest.kind {
            let mut kind_questions = Vec::new();
            for q in def.question {
                kind_questions.push(question(q)?);
            }
            let mut inserts = Vec::new();
            for insert in def.insert {
                if insert.before.is_some() == insert.after.is_some() {
                    return Err(layer_error(
                        format!(
                            "an `insert` of kind `{name}` needs exactly one of `before` and `after`"
                        ),
                        "name the line to insert before or after",
                    ));
                }
                inserts.push(InsertSpec {
                    file: insert.file,
                    before: insert.before,
                    after: insert.after,
                    line: insert.line,
                });
            }
            kinds.insert(
                name,
                KindSpec {
                    dir: def.dir,
                    questions: kind_questions,
                    inserts,
                },
            );
        }
        let migrations = load_all(&manifest.name, &tree)?;
        let layer = Self {
            name: manifest.name,
            version: manifest.version,
            language: manifest.language,
            questions,
            declarations,
            kinds,
            migrations,
            trim_blocks: manifest.render.trim_blocks,
            lstrip_blocks: manifest.render.lstrip_blocks,
            tree: Arc::new(tree),
        };
        let produced = layer.produced()?;
        for path in layer.declarations.keys() {
            if !produced.iter().any(|p| &p.path == path) {
                return Err(TemplateError::new(
                    codes::DECLARATION,
                    format!("`layer.toml` declares `{path}`, which the layer does not produce"),
                    "a declaration describes a file of `files/`",
                    format!("add `files/{path}` (or `files/{path}.j2`), or remove the declaration"),
                ));
            }
        }
        Ok(layer)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The migrations of the layer, sorted by version then id (design/04 section 8).
    #[must_use]
    pub fn migrations(&self) -> &[Migration] {
        &self.migrations
    }

    /// The language of the layer, for `add --lang`.
    #[must_use]
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    #[must_use]
    pub fn questions(&self) -> &[Question] {
        &self.questions
    }

    #[must_use]
    pub fn declaration(&self, path: &str) -> Option<&FileDecl> {
        self.declarations.get(path)
    }

    #[must_use]
    pub fn kind(&self, name: &str) -> Option<&KindSpec> {
        self.kinds.get(name)
    }

    /// The names of the kinds of this layer, sorted.
    #[must_use]
    pub fn kind_names(&self) -> Vec<&str> {
        self.kinds.keys().map(String::as_str).collect()
    }

    pub(crate) fn trim_blocks(&self) -> bool {
        self.trim_blocks
    }

    pub(crate) fn lstrip_blocks(&self) -> bool {
        self.lstrip_blocks
    }

    pub(crate) fn tree(&self) -> &Arc<BTreeMap<String, Vec<u8>>> {
        &self.tree
    }

    /// The content of the file `path` of the layer (a path relative to the layer directory).
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.tree.get(path).map(Vec::as_slice)
    }

    /// The paths of the files of the layer, sorted.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.tree.keys().map(String::as_str)
    }

    /// The files under `prefix` (`files/`, `kinds/<kind>/files/`): their path in the output,
    /// without the `.j2` of a template, sorted.
    pub(crate) fn produced_under(&self, prefix: &str) -> Result<Vec<Produced>> {
        let mut out: Vec<Produced> = Vec::new();
        for source in self.tree.keys() {
            let Some(relative) = source.strip_prefix(prefix) else {
                continue;
            };
            let (path, template) = match relative.strip_suffix(".j2") {
                Some(path) => (path, true),
                None => (relative, false),
            };
            if let Some(other) = out.iter().find(|p| p.path == path) {
                return Err(layer_error(
                    format!("`{}` and `{source}` both produce `{path}`", other.source),
                    "keep one of them",
                ));
            }
            out.push(Produced {
                path: path.to_owned(),
                source: source.clone(),
                template,
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    /// The files this layer puts in the repository.
    pub(crate) fn produced(&self) -> Result<Vec<Produced>> {
        self.produced_under("files/")
    }

    /// The hash of the whole tree of the layer: SHA-256 of one line `<sha256 of the content>
    /// <path>` per file, in path order, written `sha256:<hex>`.
    #[must_use]
    pub fn tree_hash(&self) -> String {
        let mut text = String::new();
        for (path, bytes) in self.tree.iter() {
            text.push_str(&sha256_hex(bytes));
            text.push(' ');
            text.push_str(path);
            text.push('\n');
        }
        format!("sha256:{}", sha256_hex(text.as_bytes()))
    }
}
