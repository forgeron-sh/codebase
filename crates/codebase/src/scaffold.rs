//! `codebase new` and `codebase add` (design/04 section 9, design/10 section 1).
//!
//! `new` resolves the layers of a shape, asks at most six questions, renders the repository in
//! memory, and only then writes it, with `codebase.lock` (what the layers were) and
//! `.codebase/answers.toml` (the answers and the hash of every generated file). `add` renders
//! the kind template of one of the locked layers into a new project.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::Date;
use codebase_model::CONTRACT_FILE;
use codebase_template::{
    Answers, AnswersFile, GeneratedFile, Layer, LayerSource, Lock, LockedLayer, Ownership,
    ProjectRecord, Question, QuestionKind, Rendered, Shape, TemplateError, Verdict, apply_insert,
    check_answer, codes, merge_regions, questions, render_kind, render_with, sha256_hex,
    verify_pin,
};

use crate::check::system_today;
use crate::layers::{Failure, Resolved, Resolver};

pub(crate) mod confined;

pub(crate) const LOCK_FILE: &str = "codebase.lock";
pub(crate) const ANSWERS_FILE: &str = ".codebase/answers.toml";

/// What `codebase new` was asked.
pub(crate) struct NewOptions {
    pub(crate) dir: String,
    pub(crate) shape: Option<String>,
    pub(crate) policy: Option<String>,
    pub(crate) layers: Vec<String>,
    pub(crate) defaults: bool,
    pub(crate) answers: Option<String>,
    pub(crate) into_existing: bool,
    pub(crate) today: Option<Date>,
}

/// What `codebase add` was asked.
pub(crate) struct AddOptions {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) lang: Option<String>,
    pub(crate) set: Vec<String>,
    pub(crate) accept_moved_tag: bool,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

pub(crate) fn io_error(what: &str, path: &Path, error: &std::io::Error) -> Failure {
    Failure::message(format!("cannot {what} `{}`: {error}", path.display()))
}

fn not_empty(what: String, fix: &str) -> Failure {
    TemplateError::new(
        codes::NOT_EMPTY,
        what,
        "a generated file never overwrites a file that is already there",
        fix,
    )
    .into()
}

/// The name of a directory as a default for `project_name`: lowercase words with dashes.
pub(crate) fn dir_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

pub(crate) fn read_answers_file(path: &str) -> Result<BTreeMap<String, String>, Failure> {
    let text =
        fs::read_to_string(path).map_err(|error| io_error("read", Path::new(path), &error))?;
    let table: toml::Table = text.parse().map_err(|error: toml::de::Error| {
        Failure::from(TemplateError::new(
            codes::UNREADABLE,
            format!(
                "`{path}` is not a TOML table of answers: {}",
                error.message()
            ),
            "`--answers` takes a file of `id = value` lines",
            "write one answer per line, for example `licence = \"MIT\"`",
        ))
    })?;
    let mut out = BTreeMap::new();
    for (key, value) in table {
        let text = match value {
            toml::Value::String(text) => text,
            toml::Value::Boolean(flag) => flag.to_string(),
            toml::Value::Integer(number) => number.to_string(),
            toml::Value::Float(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_)
            | toml::Value::Table(_) => {
                return Err(TemplateError::new(
                    codes::QUESTION,
                    format!(
                        "the answer `{key}` of `{path}` is not a string, a boolean or an integer"
                    ),
                    "answers are strings, booleans and integers",
                    "write the answer as a string",
                )
                .into());
            }
        };
        out.insert(key, text);
    }
    Ok(out)
}

/// Asks the questions that need an answer, on standard input and output. A line that is empty,
/// or the end of the input, takes the default. `known` are the answers that exist already (an
/// update's recorded answers): they are not asked, and the defaults of the other questions
/// may use them.
pub(crate) fn ask(
    layers: &[Layer],
    given: &mut BTreeMap<String, String>,
    known: &BTreeMap<String, String>,
    builtins: &BTreeMap<String, String>,
) -> Result<(), Failure> {
    let asked: Vec<Question> = questions(layers)?
        .into_iter()
        .filter(|q| q.ask && !given.contains_key(&q.id) && !known.contains_key(&q.id))
        .collect();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut open = true;
    for question in asked {
        let mut basis = known.clone();
        basis.extend(given.iter().map(|(id, text)| (id.clone(), text.clone())));
        let default = Answers::default_of(layers, &question.id, &basis, builtins)?;
        let shown = default.clone().unwrap_or_default();
        let choices = if question.kind == QuestionKind::Choice {
            format!(" ({})", question.choices.join(", "))
        } else {
            String::new()
        };
        let help = question
            .help
            .as_deref()
            .map_or_else(String::new, |help| format!(" - {help}"));
        loop {
            print!("? {}{choices}{help} [{shown}] \u{203a} ", question.id);
            std::io::stdout().flush().ok();
            let mut line = String::new();
            let read = if open {
                input.read_line(&mut line).unwrap_or(0)
            } else {
                0
            };
            if read == 0 {
                open = false;
                println!();
                break;
            }
            let text = line.trim_end_matches(['\n', '\r']).to_owned();
            if text.is_empty() {
                break;
            }
            match check_answer(&question, &text) {
                Ok(_) => {
                    given.insert(question.id.clone(), text);
                    break;
                }
                Err(error) => eprintln!("{error}"),
            }
        }
    }
    Ok(())
}

/// The sources of the layers of a `new`: the shape's, then the `--layer`s, each once.
fn layer_sources(
    names: &[String],
    policy: Option<&LayerSource>,
) -> Result<Vec<LayerSource>, Failure> {
    let mut out: Vec<LayerSource> = Vec::new();
    for name in names {
        let source = if name.contains(':') {
            LayerSource::parse(name)?
        } else {
            policy
                .ok_or_else(|| {
                    Failure::message(format!(
                        "the layer `{name}` is a name, which needs `--policy <source>` to say where the layers are"
                    ))
                })?
                .join(&format!("layers/{name}"))
        };
        if !out.contains(&source) {
            out.push(source);
        }
    }
    Ok(out)
}

/// The lock entry of a layer, for a repository whose root is the current directory (`update`
/// and `add` run there). The lock records a source the way `extends` of the contract spells
/// it, since `check` matches the two texts: a `path:` source that `extends` names, relative or
/// absolute (a repository made before MIS-0045), keeps that spelling; one it does not name is
/// recorded relative to the repository (MIS-0045).
pub(crate) fn locked(resolved: &Resolved) -> LockedLayer {
    let root = std::env::current_dir().unwrap_or_default();
    let mut entry = locked_at(resolved, &root);
    if let Some(spelled) = extends_spelling(&root, &resolved.source) {
        entry.source = spelled;
    }
    entry
}

/// The entry of `extends` of the contract at `root` that names the directory of the `path:`
/// source `source`, as it is written there. `None` for a `git:` or `gh:` source, a contract
/// that cannot be read, or a directory that `extends` does not name.
fn extends_spelling(root: &Path, source: &LayerSource) -> Option<String> {
    let LayerSource::Path(path) = source else {
        return None;
    };
    let directory = physical(Path::new(path))?;
    let text = fs::read_to_string(root.join(CONTRACT_FILE)).ok()?;
    let contract = codebase_contract::parse(&text).ok()?;
    contract
        .extends
        .into_iter()
        .find(|written| match LayerSource::parse(written) {
            Ok(LayerSource::Path(named)) => {
                physical(&root.join(named)).is_some_and(|named| named == directory)
            }
            _ => false,
        })
}

/// The lock entry of a layer, for the repository at `root`.
fn locked_at(resolved: &Resolved, root: &Path) -> LockedLayer {
    LockedLayer {
        name: resolved.layer.name().to_owned(),
        version: resolved.layer.version().to_owned(),
        source: recorded_source(&resolved.source, root),
        tag: resolved.pin.tag.clone(),
        commit: resolved.pin.commit.clone(),
        tree: resolved.pin.tree.clone(),
    }
}

/// A source as the contract and the lock of the repository at `root` record it (MIS-0045): a
/// `git:` or `gh:` source as it is, a `path:` source as the path from `root` to the directory,
/// with `/` separators, so that no absolute path of this machine is written. A directory that
/// has no path from `root` (another drive, a name that is not UTF-8) keeps its absolute path.
pub(crate) fn recorded_source(source: &LayerSource, root: &Path) -> String {
    match source {
        LayerSource::Path(path) => relative_path(Path::new(path), root)
            .map_or_else(|| source.to_string(), |relative| format!("path:{relative}")),
        LayerSource::Git { .. } => source.to_string(),
    }
}

/// `path` with every link of its longest existing part resolved and the rest normalised: `..`
/// of a directory that does not exist yet (the target of `new`) is not a link.
fn physical(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let absolute = std::path::absolute(path).ok()?;
    let parts: Vec<Component<'_>> = absolute.components().collect();
    for split in (1..=parts.len()).rev() {
        let head: PathBuf = parts.iter().take(split).collect();
        if let Ok(mut out) = fs::canonicalize(&head) {
            for part in parts.iter().skip(split) {
                match part {
                    Component::ParentDir => {
                        out.pop();
                    }
                    Component::Normal(name) => out.push(name),
                    Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
                }
            }
            return Some(out);
        }
    }
    None
}

/// The path from the directory `base` to `target`, `/` separated (`.` when they are the same).
fn relative_path(target: &Path, base: &Path) -> Option<String> {
    let target = physical(target)?;
    let base = physical(base)?;
    let to: Vec<_> = target.components().collect();
    let from: Vec<_> = base.components().collect();
    // Two roots (two drives) have no path between them.
    if to.first() != from.first() {
        return None;
    }
    let common = to.iter().zip(&from).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> =
        std::iter::repeat_n("..".to_owned(), from.len().saturating_sub(common)).collect();
    for part in to.iter().skip(common) {
        parts.push(part.as_os_str().to_str()?.to_owned());
    }
    if parts.is_empty() {
        Some(".".to_owned())
    } else {
        Some(parts.join("/"))
    }
}

/// Writes one generated file of `new`. Nothing is written through a link, below a component
/// that is a link or not a directory, or into a special file (MIS-0046): such a path goes to
/// `skipped` with its reason, and the other files are still written. A link to a file that
/// exists is the owner's, kept as it is; a region merge reads and writes a regular file only.
fn into_existing_write(
    target: &Path,
    path: &str,
    file: &GeneratedFile,
    into_existing: bool,
    kept: &mut Vec<String>,
    merged: &mut Vec<String>,
    skipped: &mut Vec<(String, String)>,
) -> Result<(), Failure> {
    use confined::Entry;
    let atomic = path == CONTRACT_FILE || path == LOCK_FILE;
    let entry = match confined::inspect(target, path) {
        Ok(entry) => entry,
        Err(reason) => {
            skipped.push((path.to_owned(), reason));
            return Ok(());
        }
    };
    let bytes = match entry {
        Entry::Absent => file.content.clone(),
        _ if !into_existing => {
            return Err(not_empty(
                format!("`{path}` already exists"),
                "choose a directory that is empty",
            ));
        }
        Entry::File if file.ownership == Ownership::Regions && !file.regions.is_empty() => {
            let full = target.join(path);
            let existing =
                fs::read_to_string(&full).map_err(|error| io_error("read", &full, &error))?;
            let text = merge_regions(Some(&existing), &file.regions);
            if text == existing {
                return Ok(());
            }
            merged.push(path.to_owned());
            text.into_bytes()
        }
        Entry::File | Entry::Link { dangling: false } => {
            kept.push(path.to_owned());
            return Ok(());
        }
        // Never written: `write` gives the reason.
        Entry::Link { dangling: true } | Entry::Directory | Entry::Special => file.content.clone(),
    };
    if let Some(reason) = confined::write(target, path, &bytes, atomic)? {
        merged.retain(|merged| merged != path);
        skipped.push((path.to_owned(), reason));
    }
    Ok(())
}

/// `codebase new <dir> --shape <shape> --layer <layer>...`.
pub(crate) fn new(options: &NewOptions) -> ExitCode {
    match run_new(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => failure.report(),
    }
}

fn run_new(options: &NewOptions) -> Result<(), Failure> {
    let cwd = std::env::current_dir()
        .map_err(|error| Failure::message(format!("cannot find the current directory: {error}")))?;
    let target = if Path::new(&options.dir).is_absolute() {
        PathBuf::from(&options.dir)
    } else {
        cwd.join(&options.dir)
    };
    if target.is_file() {
        return Err(not_empty(
            format!("`{}` is a file", options.dir),
            "choose a directory that does not exist yet",
        ));
    }
    // A directory that only holds `.git` (after `git init`) is empty for this purpose.
    let existing = fs::read_dir(&target)
        .map(|entries| {
            entries
                .filter_map(std::result::Result::ok)
                .filter(|entry| entry.file_name() != ".git")
                .count()
        })
        .unwrap_or(0);
    if existing > 0 && !options.into_existing {
        return Err(not_empty(
            format!("the directory `{}` is not empty", options.dir),
            "choose an empty directory, or pass `--into-existing` to add the files that are missing",
        ));
    }
    // Any entry, a dangling link included, is a lock already there (MIS-0046).
    if fs::symlink_metadata(target.join(LOCK_FILE)).is_ok() {
        return Err(not_empty(
            format!("`{}` already has a `{LOCK_FILE}`", options.dir),
            "this directory was made by `codebase new` already",
        ));
    }
    let today = options.today.or_else(system_today).ok_or_else(|| {
        Failure::message("the system clock cannot be read; pass `--today YYYY-MM-DD`")
    })?;
    let builtins = BTreeMap::from([
        ("dir_name".to_owned(), dir_name(&target)),
        ("today".to_owned(), today.to_string()),
    ]);

    let policy = options
        .policy
        .as_deref()
        .map(LayerSource::parse)
        .transpose()?;
    let mut resolver = Resolver::new(cwd);
    let shape = match (&options.shape, &policy) {
        (Some(name), Some(policy)) => Some(Shape::parse(&resolver.read_shape(policy, name)?)?),
        (Some(_), None) => {
            return Err(Failure::message(
                "`--shape` needs `--policy <source>` to say where the shapes are (path:<dir>, gh:<owner>/<repo>@<tag> or git:<url>@<tag>)",
            ));
        }
        (None, _) => None,
    };
    let mut names: Vec<String> = shape.as_ref().map(|s| s.layers.clone()).unwrap_or_default();
    names.extend(options.layers.iter().cloned());
    if names.is_empty() {
        return Err(Failure::message(
            "give `--shape <shape>` or at least one `--layer <layer>`",
        ));
    }
    let sources = layer_sources(&names, policy.as_ref())?;
    let mut resolved = Vec::new();
    for source in &sources {
        resolved.push(resolver.resolve(source)?);
    }
    let layers: Vec<Layer> = resolved.iter().map(|r| r.layer.clone()).collect();

    let mut given = match &options.answers {
        Some(file) => read_answers_file(file)?,
        None => BTreeMap::new(),
    };
    if !options.defaults && options.answers.is_none() {
        ask(&layers, &mut given, &BTreeMap::new(), &builtins)?;
    }
    let answers = Answers::resolve(&layers, &given, &builtins)?;
    // The sources of the layers are what the generated `codebase.toml` extends, as the
    // repository records them: a `path:` source relative to it (MIS-0045).
    let lists = BTreeMap::from([(
        "extends".to_owned(),
        resolved
            .iter()
            .map(|r| recorded_source(&r.source, &target))
            .collect(),
    )]);
    let mut rendered: Rendered = render_with(&layers, &answers, &lists)?;
    if let Some(shape) = &shape {
        shape.apply_skeleton(&mut rendered);
    }

    let lock = Lock::from_render(
        resolved.iter().map(|r| locked_at(r, &target)).collect(),
        &rendered,
    );
    let record = AnswersFile {
        answers: answers.values().clone(),
        files: rendered
            .files
            .iter()
            .map(|(path, file)| (path.clone(), sha(&file.content)))
            .collect(),
        projects: BTreeMap::new(),
        kept: BTreeMap::new(),
    };

    confined::require(&target, &[ANSWERS_FILE])?;
    fs::create_dir_all(&target).map_err(|error| io_error("create", &target, &error))?;
    let (mut kept, mut merged, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for (path, file) in &rendered.files {
        into_existing_write(
            &target,
            path,
            file,
            options.into_existing,
            &mut kept,
            &mut merged,
            &mut skipped,
        )?;
    }
    confined::write_required(&target, LOCK_FILE, lock.to_toml().as_bytes(), true)?;
    confined::write_required(&target, ANSWERS_FILE, record.to_toml().as_bytes(), false)?;

    let from: Vec<String> = resolved
        .iter()
        .map(|r| format!("{}@{}", r.layer.name(), r.layer.version()))
        .collect();
    println!(
        "Created {}/ from {} ({} files). Answers in {ANSWERS_FILE}.",
        options.dir,
        from.join(" + "),
        rendered.files.len() - kept.len() - skipped.len()
    );
    for path in &merged {
        eprintln!("merged {path} (the blocks of the layers were added to the file that was there)");
    }
    for path in &kept {
        eprintln!("kept {path} (it was already there and is not touched)");
    }
    for (path, reason) in &skipped {
        eprintln!("skipped {path} ({reason})");
    }
    // A directory of this machine: the contract works here, and nowhere else (MIS-0045).
    if let Some(local) = resolved
        .iter()
        .find(|r| matches!(r.source, LayerSource::Path(_)))
    {
        eprintln!(
            "note: the layers are read from a directory of this machine ({}), so this contract is not replayable elsewhere (another clone, a CI runner); `--policy gh:<owner>/<repo>@<tag>` makes one that is",
            recorded_source(&local.source, &target)
        );
    }
    // A fresh repository whose layers declare tasks for a kind (`fmt` of each crate) has no
    // project of that kind yet: `codebase run check` selects no task until one is added
    // (MIS-0047), so the first step is to add one.
    match first_kind_with_tasks(&layers, &rendered).filter(|_| !options.into_existing) {
        Some(kind) => println!(
            "Next: cd {} && git init && codebase add {kind} <name> && git add -A && codebase run check",
            options.dir
        ),
        None => println!(
            "Next: cd {} && git init && git add -A && codebase check",
            options.dir
        ),
    }
    Ok(())
}

/// The first kind, in the order of the layers, that a task of the rendered `codebase.toml` is
/// declared for (`for = "kind:crate"`).
fn first_kind_with_tasks(layers: &[Layer], rendered: &Rendered) -> Option<String> {
    let file = rendered.files.get(CONTRACT_FILE)?;
    let contract: toml::Table = std::str::from_utf8(&file.content).ok()?.parse().ok()?;
    let tasks = contract.get("tasks").and_then(toml::Value::as_table)?;
    let targeted: Vec<&str> = tasks
        .values()
        .filter_map(|task| task.get("for").and_then(toml::Value::as_str))
        .filter_map(|target| target.strip_prefix("kind:"))
        .collect();
    layers
        .iter()
        .flat_map(Layer::kind_names)
        .find(|kind| targeted.contains(kind))
        .map(str::to_owned)
}

pub(crate) fn read_text(path: &Path, what: &str, fix: &str) -> Result<String, Failure> {
    fs::read_to_string(path).map_err(|error| {
        TemplateError::new(
            codes::LOCK,
            format!("cannot read `{}`: {error}", path.display()),
            format!("{what} says how this repository was made"),
            fix,
        )
        .into()
    })
}

/// `codebase add <kind> <name>`.
pub(crate) fn add(options: &AddOptions) -> ExitCode {
    match run_add(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => failure.report(),
    }
}

fn run_add(options: &AddOptions) -> Result<(), Failure> {
    let root = std::env::current_dir()
        .map_err(|error| Failure::message(format!("cannot find the current directory: {error}")))?;
    let fix = "run `codebase add` at the root of a repository made by `codebase new`";
    let lock = Lock::parse(&read_text(&root.join(LOCK_FILE), "codebase.lock", fix)?)?;
    let mut record = AnswersFile::parse(&read_text(&root.join(ANSWERS_FILE), ANSWERS_FILE, fix)?)?;

    let mut resolver = Resolver::new(root.clone());
    let mut layers: Vec<Layer> = Vec::new();
    let mut updated: Vec<LockedLayer> = Vec::new();
    let mut moved = false;
    for entry in &lock.layers {
        let source = LayerSource::parse(&entry.source)?;
        let resolved = resolver.resolve(&source)?;
        if verify_pin(entry, &resolved.pin, options.accept_moved_tag)? == Verdict::Moved {
            moved = true;
            updated.push(locked(&resolved));
        } else {
            updated.push(entry.clone());
        }
        layers.push(resolved.layer);
    }

    let wanted = |layer: &&Layer| {
        layer.kind(&options.kind).is_some()
            && options
                .lang
                .as_deref()
                .is_none_or(|lang| layer.name() == lang || layer.language() == Some(lang))
    };
    let candidates: Vec<&Layer> = layers.iter().filter(wanted).collect();
    let owner = match candidates.as_slice() {
        [one] => *one,
        [] => {
            let kinds: Vec<String> = layers
                .iter()
                .flat_map(|l| l.kind_names().into_iter().map(str::to_owned))
                .collect();
            let lang = options
                .lang
                .as_deref()
                .map_or_else(String::new, |lang| format!(" for `--lang {lang}`"));
            return Err(TemplateError::new(
                codes::UNKNOWN_KIND,
                format!("no layer defines the kind `{}`{lang}", options.kind),
                "`codebase add` renders the kind template of a layer of this repository",
                format!("the kinds of the locked layers are: {}", kinds.join(", ")),
            )
            .into());
        }
        several => {
            let names: Vec<&str> = several.iter().map(|l| l.name()).collect();
            return Err(TemplateError::new(
                codes::UNKNOWN_KIND,
                format!(
                    "the layers {} all define the kind `{}`",
                    names.join(", "),
                    options.kind
                ),
                "`codebase add` needs to know which layer's template to render",
                "pass `--lang <language or layer>`",
            )
            .into());
        }
    };

    let answers = Answers::from_values(record.answers.clone());
    let mut extra: BTreeMap<String, String> = BTreeMap::new();
    if let Some(lang) = &options.lang {
        extra.insert("lang".to_owned(), lang.clone());
    }
    for pair in &options.set {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(Failure::message(format!(
                "`--set {pair}` is not `key=value`"
            )));
        };
        extra.insert(key.to_owned(), value.to_owned());
    }
    let output = render_kind(owner, &options.kind, &options.name, &answers, &extra)?;

    // Any entry, a dangling link included, is a project already there (MIS-0046).
    if fs::symlink_metadata(root.join(&output.dir)).is_ok() {
        return Err(not_empty(
            format!("`{}` already exists", output.dir),
            "choose another name, or remove the directory",
        ));
    }
    // A project is never written through a link (`crates` a link to a directory outside):
    // nothing at all is written then (MIS-0046).
    let mut needed: Vec<&str> = output.files.keys().map(String::as_str).collect();
    needed.push(ANSWERS_FILE);
    if moved {
        needed.push(LOCK_FILE);
    }
    confined::require(&root, &needed)?;
    let mut edits: Vec<(&str, String)> = Vec::new();
    for insert in &output.inserts {
        let path = root.join(&insert.file);
        match confined::inspect(&root, &insert.file) {
            Ok(confined::Entry::File) => {
                let text =
                    fs::read_to_string(&path).map_err(|error| io_error("read", &path, &error))?;
                let edited = apply_insert(&text, insert);
                if edited != text {
                    edits.push((&insert.file, edited));
                }
            }
            Ok(confined::Entry::Absent) => eprintln!(
                "warning: `{}` does not exist, so `{}` was not added to it",
                insert.file, insert.line
            ),
            Ok(entry) => eprintln!(
                "warning: `{}` is not a regular file ({}), so `{}` was not added to it",
                insert.file,
                confined::why(entry),
                insert.line
            ),
            Err(reason) => eprintln!(
                "warning: `{}` cannot be written ({reason}), so `{}` was not added to it",
                insert.file, insert.line
            ),
        }
    }

    for (path, file) in &output.files {
        confined::write_required(&root, path, &file.content, false)?;
    }
    for (path, text) in &edits {
        let atomic = *path == CONTRACT_FILE || *path == LOCK_FILE;
        confined::write_required(&root, path, text.as_bytes(), atomic)?;
    }
    record.projects.insert(
        output.dir.clone(),
        ProjectRecord {
            kind: options.kind.clone(),
            layer: owner.name().to_owned(),
            answers: output.answers.clone(),
            files: output
                .files
                .iter()
                .map(|(path, file)| (path.clone(), sha(&file.content)))
                .collect(),
        },
    );
    confined::write_required(&root, ANSWERS_FILE, record.to_toml().as_bytes(), false)?;
    if moved {
        let new_lock = Lock {
            layers: updated,
            tools: lock.tools,
            files: lock.files,
        };
        confined::write_required(&root, LOCK_FILE, new_lock.to_toml().as_bytes(), true)?;
    }
    println!(
        "Added {} `{}` in {}/ from {}@{} ({} files).",
        options.kind,
        options.name,
        output.dir,
        owner.name(),
        owner.version(),
        output.files.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::dir_name;
    use std::path::Path;

    #[test]
    fn a_directory_name_becomes_a_project_name() {
        assert_eq!(dir_name(Path::new("/x/Demo_App")), "demo-app");
        assert_eq!(dir_name(Path::new("/x/acme-tools")), "acme-tools");
        assert_eq!(dir_name(Path::new("/x/--odd  name--")), "odd-name");
    }
}
