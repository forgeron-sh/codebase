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
    Blob, ConflictKind, ConflictStyle, Content, Files, LayerChange, LayerState, LineRange,
    MergeInputs, MigrationState, Outcome, OutcomeKind, PlanInputs, Reason, ReferenceState,
    STATE_FILE, Side, Tree, UpdateOptions as MergeStyle, Versions, bookkeeping, changelog_excerpt,
    kept_tables, merge_update_labelled, new_answers, parse_request, plan, render_new,
    render_old_moved, run_migrations, select_migrations, target_reference, unified_diff,
};
use codebase_vcs::{GitErrorKind, dirty_paths, list_tags};

use crate::check::{self, system_today};
use crate::layers::{Failure, Resolved, Resolver};
use crate::pending::{self, Detail, Stop};
use crate::scaffold::{
    ANSWERS_FILE, LOCK_FILE, ask, confined, dir_name, io_error, locked, read_answers_file,
    read_text,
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
type Bytes = Result<Option<Vec<u8>>, String>;

fn working_tree(root: &Path) -> impl Fn(&str) -> Bytes + '_ {
    move |path: &str| match fs::read(root.join(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// The working tree as the migrations read it. A symbolic link on the way to a path is refused:
/// a migration comes from a layer, and a link must not let it read or write outside the
/// repository.
struct DiskFiles<'a> {
    root: &'a Path,
}

impl DiskFiles<'_> {
    fn walk(&self, dir: &Path, relative: &str, out: &mut Vec<String>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|error| format!("cannot read `{relative}`: {error}"))?
            .collect::<Result<_, _>>()
            .map_err(|error| format!("cannot read `{relative}`: {error}"))?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry
                .file_type()
                .map_err(|error| format!("cannot read `{relative}/{name}`: {error}"))?;
            if kind.is_symlink() || name == ".git" {
                continue;
            }
            let path = format!("{relative}/{name}");
            if kind.is_dir() {
                self.walk(&entry.path(), &path, out)?;
            } else if kind.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
}

impl Files for DiskFiles<'_> {
    fn read(&self, path: &str) -> Bytes {
        let full = self.root.join(path);
        match fs::read(&full) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) || full.is_dir() =>
            {
                Ok(None)
            }
            Err(error) => Err(format!("cannot read `{path}`: {error}")),
        }
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, String> {
        let full = self.root.join(dir);
        let mut out = Vec::new();
        let is_real_dir = fs::symlink_metadata(&full).is_ok_and(|meta| meta.is_dir());
        if is_real_dir {
            self.walk(&full, dir, &mut out)?;
        }
        Ok(out)
    }

    fn check(&self, path: &str) -> Result<(), String> {
        let mut current = self.root.to_path_buf();
        let mut shown = String::new();
        for segment in path.split('/') {
            current.push(segment);
            if !shown.is_empty() {
                shown.push('/');
            }
            shown.push_str(segment);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(format!(
                        "`{path}` goes through the symbolic link `{shown}`, which a migration does not follow; replace the link by the file or directory it points to, commit, and update again"
                    ));
                }
                Ok(_) => {}
                Err(_) => return Ok(()),
            }
        }
        Ok(())
    }
}

/// The record of the answers as the tree has it now, when a migration edited it.
fn record_in(tree: &Tree, original: &AnswersFile) -> Result<AnswersFile, Failure> {
    if !tree.is_edited(ANSWERS_FILE) {
        return Ok(original.clone());
    }
    let bytes = tree
        .read(ANSWERS_FILE)
        .map_err(Failure::message)?
        .ok_or_else(|| Failure::message(format!("a migration removed `{ANSWERS_FILE}`")))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Failure::message(format!("`{ANSWERS_FILE}` is not UTF-8 after a migration"))
    })?;
    AnswersFile::parse(&text).map_err(|error| Failure::from(error).invalid())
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
            | Reason::Conflict
            | Reason::KeptTables => {
                if outcome.kind == OutcomeKind::Deleted {
                    "removed upstream, no local changes".to_owned()
                } else {
                    "no local changes".to_owned()
                }
            }
        },
        OutcomeKind::Merged => "local + upstream, no conflict".to_owned(),
        OutcomeKind::Kept => match outcome.reason {
            // Upstream changed only the owner's kept tables: their `kept` lines say it all, a
            // line for the file would only repeat it (F2 of the MIS-0047 review).
            Reason::KeptTables => return None,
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

/// The line of a key that the merge of `outcome` kept (MIS-0047): a table the owner wrote under
/// a patched key, which replaces the layer's, or a key no layer patches any more that was
/// edited here.
fn kept_key_line(outcome: &Outcome, key: &str) -> String {
    let table = outcome
        .owned_tables
        .as_ref()
        .is_some_and(|tables| tables.iter().any(|table| table == key));
    let reason = if table {
        "your table, the layer's was not applied"
    } else {
        "yours, no layer patches it any more"
    };
    format!("{:<10}{key} of {}: {reason}", "kept", outcome.path)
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

pub(crate) fn remove_file(root: &Path, path: &Path) -> Result<(), Failure> {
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

/// Writes what the update computed: the files that differ from the disk, the removals first
/// (a file can become a directory), and next to a conflict its `.rej` or `.upstream`. Returns
/// the sidecars it wrote, by path.
/// A path in `skipped` (a link, or below one: MIS-0046) is neither written nor removed, and
/// a sidecar is never written through a link either.
fn apply(
    root: &Path,
    changes: &BTreeMap<String, Option<Vec<u8>>>,
    skipped: &BTreeMap<String, String>,
    outcomes: &[Outcome],
    style: ConflictStyle,
) -> Result<Vec<String>, Failure> {
    let mut sidecars = Vec::new();
    let skip_line = |path: &str, reason: &str| println!("{:<10}{path} ({reason})", "skipped");
    for (path, change) in changes {
        if change.is_none() && !skipped.contains_key(path) {
            remove_file(root, &root.join(path))?;
        }
    }
    for (path, change) in changes {
        if let Some(bytes) = change
            && !skipped.contains_key(path)
            && let Some(reason) = confined::write(root, path, bytes, false)?
        {
            skip_line(path, &reason);
        }
    }
    for outcome in outcomes {
        let Some(conflict) = &outcome.conflict else {
            continue;
        };
        if conflict.resolved.is_some() || skipped.contains_key(&outcome.path) {
            continue;
        }
        if style == ConflictStyle::Rej
            && let Some(rejected) = &conflict.rejected
        {
            let name = format!("{}.rej", outcome.path);
            match confined::write(root, &name, rejected.as_bytes(), false)? {
                None => sidecars.push(name),
                Some(reason) => skip_line(&name, &reason),
            }
        }
        if is_whole_file(conflict.kind)
            && let Some(sides) = &conflict.sides
            && let Some(theirs) = &sides.theirs
            && sides.yours.as_ref() != Some(theirs)
        {
            let name = format!("{}.upstream", outcome.path);
            match confined::write(root, &name, theirs, false)? {
                None => sidecars.push(name),
                Some(reason) => skip_line(&name, &reason),
            }
        }
    }
    sidecars.sort();
    Ok(sidecars)
}

fn text_of(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// The unified diff of every file the update would write, for `--dry-run`: `changes` is what
/// differs from the disk, `read` reads the disk.
fn diffs(changes: &BTreeMap<String, Option<Vec<u8>>>, read: &dyn Fn(&str) -> Bytes) -> String {
    let mut out = String::new();
    for (path, new) in changes {
        let new: Option<&[u8]> = new.as_deref();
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
    pending::refuse_when_pending(&root)?;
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

    // The migrations of the layers that change version. The `before` ones edit the working
    // tree in memory, and the merge below reads that tree; nothing is written until the whole
    // update is computed.
    let disk = DiskFiles { root: &root };
    let mut tree = Tree::new(&disk);
    let migration_changes: Vec<LayerChange> = new_layers
        .iter()
        .zip(&layers.old)
        .map(|(layer, old)| LayerChange {
            layer,
            old_version: old.version(),
        })
        .collect();
    let selected = select_migrations(&migration_changes)?;
    let mut migrated = run_migrations(&mut tree, &selected, Phase::Before)?;
    // `rename_project` may have renamed a project of the answers file: the new render and the
    // merge go by the record as the tree has it now. The old render does not (it was made
    // above, from the record on the disk).
    let record_now = record_in(&tree, &record)?;

    let rendering = render_new(
        &new_layers,
        &sources,
        &answers.answers,
        &record_now.projects,
    )?;
    let read_disk = working_tree(&root);
    let read = |path: &str| tree.read(path);
    let plan = plan(&PlanInputs {
        old: &base,
        new: &rendering,
        lock: &lock,
        tree: &read,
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
            record: &record_now,
            tree: &read,
            options: MergeStyle {
                style: options.conflict,
                yours_label: "yours",
                upstream_label: "upstream",
            },
        },
        &label,
    )?;

    // What the handoff of an agent needs of each conflicted file: the three versions as the
    // update saw them (`W` is read now, before the merged result goes into the tree), and the
    // layers that produce it.
    let mut details: BTreeMap<String, Detail> = BTreeMap::new();
    for outcome in outcomes
        .iter()
        .filter(|outcome| pending::is_open_conflict(outcome))
    {
        let old = if base.two_way.contains(&outcome.path) {
            None
        } else {
            base.rendering.files.get(&outcome.path)
        };
        let new = rendering.files.get(&outcome.path);
        let yours = read(&outcome.path).ok().flatten();
        let layers = new
            .or_else(|| base.rendering.files.get(&outcome.path))
            .map(|entry| entry.layers.clone())
            .unwrap_or_default();
        details.insert(
            outcome.path.clone(),
            Detail {
                layers,
                versions: Versions {
                    base: old.map(|entry| Blob::new(&entry.content)),
                    yours: yours.as_deref().map(Blob::new),
                    upstream: new.map(|entry| Blob::new(&entry.content)),
                },
            },
        );
    }

    // The merged result goes into the tree, and the `after` migrations run on it. A migration
    // that cannot apply stops here, with nothing written.
    for outcome in &outcomes {
        match &outcome.content {
            Content::Write(bytes) => tree.write(&outcome.path, bytes.clone()),
            Content::Remove => tree.remove(&outcome.path),
            Content::Leave => {}
        }
    }
    migrated.extend(run_migrations(&mut tree, &selected, Phase::After)?);
    let file_changes = tree.changes().map_err(Failure::message)?;
    let skipped = confined::blocked(&root, &file_changes);
    let record_final = record_in(&tree, &record)?;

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
    // One line per path whose outcome is not `unchanged`, and one per step that migrated
    // something, sorted by path; at one path the outcome comes first.
    let mut lines: Vec<(&str, u8, usize, String)> = Vec::new();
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
                &outcome.path,
                0,
                lines.len(),
                format!("{word:<10}{} ({reason})", outcome.path),
            ));
        }
        // One line per key the merge kept as it is in the working tree (MIS-0047), after the
        // line of its file.
        for key in &outcome.kept_keys {
            lines.push((&outcome.path, 0, lines.len(), kept_key_line(outcome, key)));
        }
    }
    // A path that is a link or below one is never written (MIS-0046): one line says so, after
    // the line of its outcome.
    for (path, reason) in &skipped {
        lines.push((
            path,
            2,
            lines.len(),
            format!("{:<10}{path} ({reason})", "skipped"),
        ));
    }
    for step in &migrated {
        lines.push((
            &step.path,
            1,
            lines.len(),
            format!(
                "{:<10}{} (migration {})",
                "migrated", step.what, step.origin
            ),
        ));
    }
    lines.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
    for (_, _, _, line) in &lines {
        println!("{line}");
    }
    // A conflict on a skipped path is not one: nothing is written there, the `skipped` line
    // says so, and the update does not stay pending on it (MIS-0046).
    let conflicts = outcomes
        .iter()
        .filter(|outcome| {
            outcome.kind == OutcomeKind::Conflict
                && !skipped.contains_key(&outcome.path)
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
        let text = diffs(&file_changes, &read_disk);
        if !text.is_empty() {
            println!();
            print!("{text}");
        }
        return Ok(ExitCode::from(u8::from(conflicts > 0)));
    }

    // What the repository becomes once every conflict is resolved: `extends`, the lock, the
    // answers. Computed before anything is written, so that a failure leaves the tree alone.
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
    let mut kept = bookkeeping(
        &new_layers,
        locked_layers.clone(),
        &answers.answers,
        &lock,
        &record_final,
        &|path| root.join(path).exists(),
    )?;
    // The tables kept as the owner's are remembered, so that the next release that changes one
    // keeps it again instead of calling it a conflict (MIS-0047). A skipped path is not written:
    // what is recorded for it stays.
    let merged: Vec<Outcome> = outcomes
        .iter()
        .filter(|outcome| !skipped.contains_key(&outcome.path))
        .cloned()
        .collect();
    kept.record.kept = kept_tables(&record_final.kept, &merged);

    confined::require(&root, &[CONTRACT_FILE, LOCK_FILE, ANSWERS_FILE, STATE_FILE])?;
    let sidecars = apply(&root, &file_changes, &skipped, &outcomes, options.conflict)?;
    if conflicts > 0 {
        println!("{}.", plural(conflicts, "conflict"));
        let states = lock
            .layers
            .iter()
            .zip(&locked_layers)
            .zip(&new_layers)
            .map(|((entry, now), layer)| LayerState {
                name: now.name.clone(),
                source: now.source.clone(),
                from: entry.version.clone(),
                to: now.version.clone(),
                tag: now.tag.clone(),
                commit: now.commit.clone(),
                tree: now.tree.clone(),
                changelog: layer
                    .file("CHANGELOG.md")
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    .map(|text| changelog_excerpt(text, &entry.version, &now.version)),
            })
            .collect();
        // A skipped path is not part of the update: `--abort` does not restore it and
        // `--continue` does not look at it (MIS-0046).
        let written: Vec<Outcome> = outcomes
            .iter()
            .filter(|outcome| !skipped.contains_key(&outcome.path))
            .cloned()
            .collect();
        pending::write_state(&Stop {
            root: &root,
            outcomes: &written,
            migrated: file_changes
                .keys()
                .filter(|path| !skipped.contains_key(*path))
                .cloned()
                .collect(),
            sidecars,
            layers: states,
            lock_text: kept.lock.to_toml(),
            answers_text: kept.record.to_toml(),
            extends: changes
                .iter()
                .map(|change| ReferenceState {
                    source: change.source.clone(),
                    from: change.from.clone(),
                    to: change.to.clone(),
                })
                .collect(),
            migrations: migrated
                .iter()
                .map(|step| MigrationState {
                    path: step.path.clone(),
                    what: step.what.clone(),
                    origin: step.origin.clone(),
                })
                .collect(),
            details,
        })?;
        println!("{}", pending::NEXT_STEPS);
        println!("{}", pending::HANDOFF_HINT);
        return Ok(ExitCode::from(1));
    }
    println!("Updated, no conflict.");

    // The repository moves to the new version.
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
            confined::write_required(&root, CONTRACT_FILE, rewritten.text.as_bytes(), false)?;
        }
    }
    confined::write_required(&root, LOCK_FILE, kept.lock.to_toml().as_bytes(), false)?;
    confined::write_required(&root, ANSWERS_FILE, kept.record.to_toml().as_bytes(), false)?;

    Ok(check::run(&check::Options {
        strict: false,
        staged: false,
        format: check::Format::Text,
        delegates: false,
        today: options.today,
    }))
}
