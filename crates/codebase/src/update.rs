//! `codebase update` (design/04 sections 5 and 6, design/10 sections 2 and 13).
//!
//! The command resolves the layers the lock names (`O`) and the ones it goes to (`N`), asks
//! the questions the new layers added, plans and merges every path (`codebase-update`), prints
//! one line per path that did not stay as it was, and writes the files. Only when no conflict
//! is left does it move the repository to the new version: the references of `extends`, then
//! `codebase.lock` and `.codebase/answers.toml`, then `codebase check`. While a conflict is
//! left the three files stay as they were, so the repository still says which version it is
//! at, and `--dry-run` writes nothing at all.

use std::collections::BTreeMap;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Date, parse};
use codebase_model::CONTRACT_FILE;
use codebase_template::{
    Answer, AnswersFile, Layer, LayerSource, Lock, LockedLayer, Ownership, Phase, ReferenceChange,
    TemplateError, codes, questions, rewrite_extends, verify_pin,
};
use codebase_update::{
    ConflictKind, ConflictStyle, Content, LineRange, MergeInputs, Outcome, OutcomeKind, PlanInputs,
    Reason, Side, UpdateOptions as MergeStyle, Workspace, bookkeeping, merge_update_labelled,
    new_answers, parse_request, plan, render_new, render_old_moved, run_migrations, select,
    target_reference, unified_diff,
};
use codebase_vcs::{GitErrorKind, dirty_paths, list_tags};

use crate::check::{self, system_today};
use crate::layers::{Failure, Resolved, Resolver};
use crate::scaffold::{
    ANSWERS_FILE, LOCK_FILE, ask, dir_name, io_error, locked, read_answers_file, read_text,
    write_file,
};
use crate::workspace::{EXIT_CONTRACT, fail};

/// What `codebase update` was asked.
pub(crate) struct Options {
    pub(crate) to: Vec<String>,
    pub(crate) defaults: bool,
    pub(crate) answers: Option<String>,
    pub(crate) dry_run: bool,
    pub(crate) conflict: ConflictStyle,
    pub(crate) accept_moved_tag: bool,
    pub(crate) today: Option<Date>,
}

/// `codebase update`.
pub(crate) fn run(options: &Options) -> ExitCode {
    match update(options) {
        Ok(code) => code,
        Err(failure) => failure.report(),
    }
}

fn refuse(code: &'static str, what: String, why: &str, fix: &str) -> Failure {
    TemplateError::new(code, what, why, fix).into()
}

/// The tree must hold nothing that is not committed (DEC-0046): an update writes into it, and
/// what it wrote could not be told from what the user wrote.
fn require_clean(root: &Path) -> Result<(), Failure> {
    match dirty_paths(root) {
        Ok(paths) if paths.is_empty() => Ok(()),
        Ok(paths) => {
            let shown: Vec<&str> = paths.iter().take(5).map(String::as_str).collect();
            let more = paths.len().saturating_sub(shown.len());
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            Err(refuse(
                codes::DIRTY_TREE,
                format!("the working tree has changes: {}{more}", shown.join(", ")),
                "an update merges the layers' new files into the working tree; with changes that are not committed it could not tell your work from its own (design/04 section 5.1)",
                "commit or stash your changes (`git stash -u`), then run `codebase update` again",
            ))
        }
        Err(error) => match error.kind {
            GitErrorKind::NotARepository => Err(refuse(
                codes::NOT_A_WORK_TREE,
                format!("`{}` is not a git work tree", root.display()),
                "an update changes many files at once; git is what lets you review and undo it",
                "run `git init`, commit the repository, then run `codebase update` again",
            )),
            GitErrorKind::NotInstalled | GitErrorKind::Failed => Err(Failure::Git(error)),
        },
    }
}

/// What reading a file of the working tree gives: its bytes, `None` when it is not there.
type Tree = Result<Option<Vec<u8>>, String>;

fn working_tree(root: &Path) -> impl Fn(&str) -> Tree + '_ {
    move |path: &str| match fs::read(root.join(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// The files at or below `dir` (`/` paths from the root, without `.git`), for the steps of a
/// migration that move or delete a directory. A file or a missing directory has none.
fn list_files(root: &Path, dir: &str) -> Result<Vec<String>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
        // A file, or nothing: the error kind of reading one as a directory differs by system.
        if !dir.is_dir() {
            return Ok(());
        }
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(());
            }
            Err(error) => return Err(error.to_string()),
        };
        for entry in entries {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out)?;
            } else if let Ok(relative) = path.strip_prefix(root) {
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, &root.join(dir), &mut out)?;
    out.sort();
    Ok(out)
}

/// The source with another reference.
fn with_reference(source: &LayerSource, tag: &str) -> LayerSource {
    match source {
        LayerSource::Path(path) => LayerSource::Path(path.clone()),
        LayerSource::Git {
            gh, repo, subdir, ..
        } => LayerSource::Git {
            gh: *gh,
            repo: repo.clone(),
            subdir: subdir.clone(),
            reference: Some(tag.to_owned()),
        },
    }
}

/// With no terminal, no `--defaults` and no `--answers`, nothing can answer a new question that
/// has no default (a `path?` question): that is an error, not a guess (design/10 section 2).
fn require_answers(
    layers: &[Layer],
    recorded: &BTreeMap<String, Answer>,
    given: &BTreeMap<String, String>,
) -> Result<(), Failure> {
    for question in questions(layers)? {
        if recorded.contains_key(&question.id) || given.contains_key(&question.id) {
            continue;
        }
        if question.ask && question.default.is_none() {
            return Err(refuse(
                codes::NEEDS_ANSWER,
                format!(
                    "the new question `{}` has no answer and no default",
                    question.id
                ),
                "an update asks the questions the new layers added; without a terminal it cannot prompt (design/10 section 2)",
                &format!(
                    "give the answer in a file with `--answers <file>` (`{} = \"...\"`), or pass `--defaults` to leave it unanswered",
                    question.id
                ),
            ));
        }
    }
    Ok(())
}

/// `lines 5-9`, `line 7`, `lines 5-9, 20-22`.
fn ranges(lines: &[LineRange]) -> String {
    let parts: Vec<String> = lines
        .iter()
        .map(|range| {
            if range.end <= range.start {
                range.start.to_string()
            } else {
                format!("{}-{}", range.start, range.end)
            }
        })
        .collect();
    let single = matches!(lines, [one] if one.end <= one.start);
    format!(
        "{} {}",
        if single { "line" } else { "lines" },
        parts.join(", ")
    )
}

const NO_BASE: &str = "CBK-0412: base not reproduced";

fn conflict_reason(outcome: &Outcome) -> String {
    let Some(conflict) = &outcome.conflict else {
        return "conflict".to_owned();
    };
    let what = match conflict.kind {
        ConflictKind::Lines if conflict.lines.is_empty() => {
            "both changed the same lines".to_owned()
        }
        ConflictKind::Lines => format!("both changed {}", ranges(&conflict.lines)),
        ConflictKind::Keys => {
            let keys: Vec<&str> = conflict.keys.iter().map(|k| k.key.as_str()).collect();
            match keys.as_slice() {
                [one] => format!("key {one} changed on both sides"),
                several => format!("keys {} changed on both sides", several.join(", ")),
            }
        }
        ConflictKind::Binary => "binary file changed on both sides".to_owned(),
        ConflictKind::Add => "added on both sides, with different content".to_owned(),
        ConflictKind::DeletedUpstream => "edited here, removed upstream".to_owned(),
        ConflictKind::DeletedLocally => "removed here, changed upstream".to_owned(),
        ConflictKind::NoBase => NO_BASE.to_owned(),
        ConflictKind::OwnershipChanged => "ownership changed upstream".to_owned(),
        ConflictKind::RegionDeleted => {
            format!(
                "region {} removed upstream, edited here",
                conflict.regions.join(", ")
            )
        }
        ConflictKind::RegionMissing => {
            format!(
                "markers of region {} missing here",
                conflict.regions.join(", ")
            )
        }
        ConflictKind::Unreadable => "not readable as its format".to_owned(),
    };
    match conflict.resolved {
        Some(Side::Ours) => format!("{what}, kept yours"),
        Some(Side::Theirs) => format!("{what}, took upstream"),
        None => what,
    }
}

/// The word and the reason of the line of a path; `None` for a path that did not change.
/// `owner` is `base 1.1.0`, the layer a new file comes from.
fn describe(outcome: &Outcome, owner: &str) -> Option<(&'static str, String)> {
    let word = match outcome.kind {
        OutcomeKind::Unchanged => return None,
        OutcomeKind::Conflict => match &outcome.conflict {
            Some(conflict) if conflict.resolved.is_some() => "resolved",
            Some(_) | None => "conflict",
        },
        OutcomeKind::Created
        | OutcomeKind::Updated
        | OutcomeKind::Merged
        | OutcomeKind::Kept
        | OutcomeKind::Deleted => outcome.kind.as_str(),
    };
    let reason = match outcome.kind {
        OutcomeKind::Unchanged => return None,
        OutcomeKind::Created => format!("new in {owner}"),
        OutcomeKind::Updated | OutcomeKind::Deleted => match outcome.reason {
            Reason::TwoWay => NO_BASE.to_owned(),
            Reason::NewUpstream
            | Reason::Seeded
            | Reason::NoLocalChanges
            | Reason::UpstreamUnchanged
            | Reason::SameChange
            | Reason::UpToDate
            | Reason::LocalAndUpstream
            | Reason::DeletedLocally
            | Reason::NotGenerated
            | Reason::Conflict => {
                if outcome.kind == OutcomeKind::Deleted {
                    "removed upstream, no local changes".to_owned()
                } else {
                    "no local changes".to_owned()
                }
            }
        },
        OutcomeKind::Merged => "local + upstream, no conflict".to_owned(),
        OutcomeKind::Kept => match outcome.reason {
            Reason::Seeded => "seeded: yours since creation".to_owned(),
            Reason::DeletedLocally => "deleted here, stays deleted".to_owned(),
            Reason::NotGenerated => "yours, no layer generates it".to_owned(),
            Reason::TwoWay => NO_BASE.to_owned(),
            Reason::NewUpstream
            | Reason::NoLocalChanges
            | Reason::UpstreamUnchanged
            | Reason::SameChange
            | Reason::UpToDate
            | Reason::LocalAndUpstream
            | Reason::Conflict => "yours, unchanged upstream".to_owned(),
        },
        OutcomeKind::Conflict => conflict_reason(outcome),
    };
    Some((word, reason))
}

fn is_whole_file(kind: ConflictKind) -> bool {
    match kind {
        ConflictKind::Binary
        | ConflictKind::NoBase
        | ConflictKind::DeletedLocally
        | ConflictKind::DeletedUpstream
        | ConflictKind::OwnershipChanged
        | ConflictKind::Unreadable => true,
        ConflictKind::Lines
        | ConflictKind::Keys
        | ConflictKind::Add
        | ConflictKind::RegionDeleted
        | ConflictKind::RegionMissing => false,
    }
}

fn remove_file(root: &Path, path: &Path) -> Result<(), Failure> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error("remove", path, &error)),
    }
    // Git does not keep empty directories: do not leave the ones the file was alone in.
    let mut dir = path.parent();
    while let Some(current) = dir {
        if current == root || fs::remove_dir(current).is_err() {
            break;
        }
        dir = current.parent();
    }
    Ok(())
}

/// What the update changes in the files: the merge and the migrations together, by path.
type Changes = BTreeMap<String, Option<Vec<u8>>>;

/// Writes the changes, and next to a conflict its `.rej` or `.upstream`.
fn apply(
    root: &Path,
    changes: &Changes,
    outcomes: &[Outcome],
    style: ConflictStyle,
) -> Result<(), Failure> {
    for (path, change) in changes {
        let full = root.join(path);
        match change {
            Some(bytes) => write_file(&full, bytes)?,
            None => remove_file(root, &full)?,
        }
    }
    for outcome in outcomes {
        let Some(conflict) = &outcome.conflict else {
            continue;
        };
        if conflict.resolved.is_some() {
            continue;
        }
        if style == ConflictStyle::Rej
            && let Some(rejected) = &conflict.rejected
        {
            write_file(
                &root.join(format!("{}.rej", outcome.path)),
                rejected.as_bytes(),
            )?;
        }
        if is_whole_file(conflict.kind)
            && let Some(sides) = &conflict.sides
            && let Some(theirs) = &sides.theirs
            && sides.yours.as_ref() != Some(theirs)
        {
            write_file(&root.join(format!("{}.upstream", outcome.path)), theirs)?;
        }
    }
    Ok(())
}

fn text_of(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// The unified diff of every file the update would write, for `--dry-run`.
fn diffs(changes: &Changes, read: &dyn Fn(&str) -> Tree) -> String {
    let mut out = String::new();
    for (path, change) in changes {
        let new: Option<&[u8]> = change.as_deref();
        let old = read(path).ok().flatten();
        let old_name = if old.is_some() {
            format!("a/{path}")
        } else {
            "/dev/null".to_owned()
        };
        let new_name = if new.is_some() {
            format!("b/{path}")
        } else {
            "/dev/null".to_owned()
        };
        let old_text = old.as_deref().map(text_of);
        let new_text = new.map(text_of);
        match (old_text, new_text) {
            (Some(None), _) | (_, Some(None)) => {
                out.push_str(&format!("Binary file {path} differs\n"));
            }
            (old_text, new_text) => out.push_str(&unified_diff(
                &old_name,
                &new_name,
                old_text.flatten().unwrap_or(""),
                new_text.flatten().unwrap_or(""),
            )),
        }
    }
    out
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// What the layers a lock names were resolved to, and what they go to.
struct Layers {
    old: Vec<Layer>,
    new: Vec<Resolved>,
    /// The layers whose tag moved and was accepted.
    moved: Vec<String>,
}

fn resolve_layers(
    resolver: &mut Resolver,
    lock: &Lock,
    options: &Options,
) -> Result<Layers, Failure> {
    let mut old = Vec::new();
    let mut moved = Vec::new();
    let mut sources = Vec::new();
    for entry in &lock.layers {
        let source = LayerSource::parse(&entry.source).map_err(|e| Failure::from(e).invalid())?;
        let resolved = resolver.resolve(&source)?;
        // A `path:` layer is the directory as it is now (DEC-0050); a git layer must be what
        // the lock pinned, or the tag moved.
        if !matches!(source, LayerSource::Path(_))
            && verify_pin(entry, &resolved.pin, options.accept_moved_tag)?
                == codebase_template::Verdict::Moved
        {
            moved.push(entry.name.clone());
        }
        old.push(resolved.layer);
        sources.push(source);
    }

    let requests = options
        .to
        .iter()
        .map(|text| parse_request(text))
        .collect::<Result<Vec<_>, _>>()?;
    for request in &requests {
        if !lock.layers.iter().any(|entry| entry.name == request.layer) {
            let names: Vec<&str> = lock.layers.iter().map(|e| e.name.as_str()).collect();
            return Err(refuse(
                codes::UNKNOWN_LAYER,
                format!(
                    "`--to {}@{}` names a layer that `{LOCK_FILE}` does not have",
                    request.layer, request.reference
                ),
                "an update moves the layers the repository was made from",
                &format!("the layers are: {}", names.join(", ")),
            ));
        }
    }
    let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut new = Vec::new();
    for (entry, source) in lock.layers.iter().zip(&sources) {
        let names = match source.url() {
            Some(url) => {
                if !tags.contains_key(&url) {
                    let found = list_tags(&url)?;
                    tags.insert(url.clone(), found.into_iter().map(|t| t.name).collect());
                }
                tags.get(&url).cloned().unwrap_or_default()
            }
            None => Vec::new(),
        };
        let target = target_reference(&entry.name, source, &requests, &names)?;
        let new_source = match target {
            Some(tag) => with_reference(source, &tag),
            None => source.clone(),
        };
        new.push(resolver.resolve(&new_source)?);
    }
    Ok(Layers { old, new, moved })
}

fn update(options: &Options) -> Result<ExitCode, Failure> {
    let root = std::env::current_dir()
        .map_err(|error| Failure::message(format!("cannot find the current directory: {error}")))?;
    require_clean(&root)?;

    let contract = fs::read_to_string(root.join(CONTRACT_FILE)).map_err(|error| {
        Failure::from(TemplateError::new(
            codes::UNREADABLE,
            format!("cannot read `{CONTRACT_FILE}`: {error}"),
            "an update rewrites the references of `extends` in the contract",
            "run `codebase update` at the root of a repository made by `codebase new`",
        ))
        .invalid()
    })?;
    if let Err(diagnostics) = parse(&contract) {
        return Ok(fail(CONTRACT_FILE, &contract, &diagnostics, EXIT_CONTRACT));
    }
    let fix = "run `codebase update` at the root of a repository made by `codebase new`";
    let lock =
        Lock::parse(&read_text(&root.join(LOCK_FILE), LOCK_FILE, fix).map_err(Failure::invalid)?)
            .map_err(|e| Failure::from(e).invalid())?;
    let record = AnswersFile::parse(
        &read_text(&root.join(ANSWERS_FILE), ANSWERS_FILE, fix).map_err(Failure::invalid)?,
    )
    .map_err(|e| Failure::from(e).invalid())?;

    let mut resolver = Resolver::new(root.clone());
    let layers = resolve_layers(&mut resolver, &lock, options)?;
    let base = render_old_moved(&lock, &record, &layers.old, &layers.moved)?;

    let changed: Vec<bool> = lock
        .layers
        .iter()
        .zip(&layers.new)
        .map(|(entry, now)| now.pin.tree != entry.tree || now.pin.tag != entry.tag)
        .collect();
    // A `seeded` file that the layers no longer render (a directory a shape keeps) is not a
    // path of the update that needs the layers' old version.
    let two_way = base
        .two_way
        .iter()
        .any(|path| lock.files.get(path).map(|file| file.ownership) != Some(Ownership::Seeded));
    if !changed.iter().any(|changed| *changed) && !two_way {
        let list: Vec<String> = lock
            .layers
            .iter()
            .map(|entry| format!("{} {}", entry.name, entry.version))
            .collect();
        println!("Up to date: {}.", list.join(", "));
        return Ok(ExitCode::SUCCESS);
    }

    let today = options.today.or_else(system_today).ok_or_else(|| {
        Failure::message("the system clock cannot be read; pass `--today YYYY-MM-DD`")
    })?;
    let builtins = BTreeMap::from([
        ("dir_name".to_owned(), dir_name(&root)),
        ("today".to_owned(), today.to_string()),
    ]);
    let new_layers: Vec<Layer> = layers.new.iter().map(|r| r.layer.clone()).collect();
    let mut given = match &options.answers {
        Some(file) => read_answers_file(file)?,
        None => BTreeMap::new(),
    };
    if !options.defaults && options.answers.is_none() && std::io::stdin().is_terminal() {
        let known: BTreeMap<String, String> = record
            .answers
            .iter()
            .map(|(id, answer)| (id.clone(), answer.to_string()))
            .collect();
        ask(&new_layers, &mut given, &known, &builtins)?;
    }
    if !options.defaults && options.answers.is_none() && !std::io::stdin().is_terminal() {
        require_answers(&new_layers, &record.answers, &given)?;
    }
    let answers = new_answers(&record.answers, &new_layers, &given, &builtins)?;

    let sources: Vec<String> = layers.new.iter().map(|r| r.source.to_string()).collect();
    // Migrations (design/04 section 8): everything happens in memory, on a view of the working
    // tree. The `before` ones run now, so that the merge sees the tree they leave.
    let read = working_tree(&root);
    let list = |dir: &str| list_files(&root, dir);
    let mut workspace = Workspace::new(&read, &list);
    let old_versions: Vec<(&str, &str)> = lock
        .layers
        .iter()
        .map(|entry| (entry.name.as_str(), entry.version.as_str()))
        .collect();
    let mut projects = record.projects.clone();
    let before_steps = select(&old_versions, &new_layers, Phase::Before)?;
    let mut executed = run_migrations(&mut workspace, &before_steps, &mut projects)?;
    let rendering = render_new(&new_layers, &sources, &answers.answers, &projects)?;
    let plan = plan(&PlanInputs {
        old: &base,
        new: &rendering,
        lock: &lock,
        tree: &workspace,
        dropped_answers: answers.dropped.clone(),
    })?;
    // `base 1.1.0`: the first layer that makes a file, at the version it goes to.
    let owner_of = |path: &str| -> Option<String> {
        let entry = rendering
            .files
            .get(path)
            .or_else(|| base.rendering.files.get(path))?;
        let name = entry.layers.first()?;
        let layer = new_layers.iter().find(|layer| layer.name() == name)?;
        Some(format!("{name} {}", layer.version()))
    };
    let label = |path: &str| -> String {
        match owner_of(path) {
            Some(owner) => format!("upstream {}", owner.replace(' ', "@")),
            None => "upstream".to_owned(),
        }
    };
    let outcomes = merge_update_labelled(
        &MergeInputs {
            plan: &plan,
            old: &base,
            new: &rendering,
            record: &record,
            tree: &workspace,
            options: MergeStyle {
                style: options.conflict,
                yours_label: "yours",
                upstream_label: "upstream",
            },
        },
        &label,
    )?;

    // The merged result, then the `after` migrations on it.
    for outcome in &outcomes {
        let content = match &outcome.content {
            Content::Write(bytes) => Some(Some(bytes.clone())),
            Content::Remove => Some(None),
            Content::Leave => None,
        };
        if let Some(content) = content {
            workspace.put(&outcome.path, content).map_err(|message| {
                Failure::message(format!("cannot read `{}`: {message}", outcome.path))
            })?;
        }
    }
    let after_steps = select(&old_versions, &new_layers, Phase::After)?;
    executed.extend(run_migrations(&mut workspace, &after_steps, &mut projects)?);

    let versions: Vec<String> = lock
        .layers
        .iter()
        .zip(&layers.new)
        .zip(&changed)
        .map(|((entry, now), changed)| {
            if *changed {
                format!("{} {} → {}", entry.name, entry.version, now.layer.version())
            } else {
                format!("{} {} (unchanged)", entry.name, entry.version)
            }
        })
        .collect();
    println!(
        "Updating {}: {}",
        plural(lock.layers.len(), "layer"),
        versions.join(", ")
    );
    // One line per path and per executed step, sorted by path; for a path, the outcome of the
    // merge first, then the steps in the order they ran.
    let mut lines: Vec<(String, u8, String)> = Vec::new();
    for outcome in &outcomes {
        // A seeded file the layers did not change has nothing to report.
        let untouched = outcome.kind == OutcomeKind::Kept
            && outcome.reason == Reason::Seeded
            && match (
                base.rendering.files.get(&outcome.path),
                rendering.files.get(&outcome.path),
            ) {
                (Some(old), Some(new)) => old.content == new.content,
                (Some(_), None) | (None, Some(_)) | (None, None) => false,
            };
        if untouched {
            continue;
        }
        let owner = owner_of(&outcome.path).unwrap_or_default();
        if let Some((word, reason)) = describe(outcome, &owner) {
            lines.push((
                outcome.path.clone(),
                0,
                format!("{word:<10}{} ({reason})", outcome.path),
            ));
        }
    }
    for step in &executed {
        lines.push((
            step.path.clone(),
            1,
            format!(
                "{:<10}{} (migration {})",
                "migrated", step.what, step.migration
            ),
        ));
    }
    lines.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    for (_, _, line) in &lines {
        println!("{line}");
    }
    let conflicts = outcomes
        .iter()
        .filter(|outcome| {
            outcome.kind == OutcomeKind::Conflict
                && outcome
                    .conflict
                    .as_ref()
                    .is_none_or(|conflict| conflict.resolved.is_none())
        })
        .count();

    if options.dry_run {
        if conflicts == 0 {
            println!("Dry run: no conflict, nothing written.");
        } else {
            println!(
                "Dry run: {}, nothing written.",
                plural(conflicts, "conflict")
            );
        }
        let text = diffs(workspace.changes(), &read);
        if !text.is_empty() {
            println!();
            print!("{text}");
        }
        return Ok(ExitCode::from(u8::from(conflicts > 0)));
    }

    apply(&root, workspace.changes(), &outcomes, options.conflict)?;
    if conflicts > 0 {
        println!("{}.", plural(conflicts, "conflict"));
        return Ok(ExitCode::from(1));
    }
    println!("Updated, no conflict.");

    // The repository moves to the new version: `extends`, the lock, the answers.
    let locked_layers: Vec<LockedLayer> = layers.new.iter().map(locked).collect();
    let mut changes = Vec::new();
    for (entry, now) in lock.layers.iter().zip(&layers.new) {
        let before = LayerSource::parse(&entry.source).map_err(Failure::from)?;
        if let (Some(from), Some(to)) = (before.reference(), now.source.reference())
            && from != to
        {
            changes.push(ReferenceChange {
                source: entry.source.clone(),
                from: from.to_owned(),
                to: to.to_owned(),
            });
        }
    }
    if !changes.is_empty() {
        let text = fs::read_to_string(root.join(CONTRACT_FILE))
            .map_err(|error| io_error("read", Path::new(CONTRACT_FILE), &error))?;
        let rewritten = rewrite_extends(&text, &changes).map_err(Failure::from)?;
        for source in &rewritten.missing {
            eprintln!(
                "warning: `extends` of `{CONTRACT_FILE}` has no entry `{source}`: change its reference by hand"
            );
        }
        if rewritten.text != text {
            write_file(&root.join(CONTRACT_FILE), rewritten.text.as_bytes())?;
        }
    }
    let migrated_record = AnswersFile {
        projects,
        ..record.clone()
    };
    let kept = bookkeeping(
        &new_layers,
        locked_layers,
        &answers.answers,
        &lock,
        &migrated_record,
        &|path| root.join(path).exists(),
    )?;
    write_file(&root.join(LOCK_FILE), kept.lock.to_toml().as_bytes())?;
    write_file(&root.join(ANSWERS_FILE), kept.record.to_toml().as_bytes())?;

    Ok(check::run(&check::Options {
        strict: false,
        staged: false,
        format: check::Format::Text,
        delegates: false,
        today: options.today,
    }))
}
