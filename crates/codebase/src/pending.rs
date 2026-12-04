//! A pending update: `.codebase/update/state.json`, `codebase update --continue`, `--abort` and
//! `--status` (design/04 section 5.6, DEC-0044, MIS-0015).
//!
//! `update` writes the state when conflicts remain. The three commands read it. Codebase, not
//! whoever resolved the conflicts, decides that the update is finished: `--continue` verifies
//! the resolution (no marker, no sidecar, nothing changed outside what the update allows),
//! moves the repository to the new version from the texts the state holds (no network), runs
//! `codebase check`, and only then removes the state. `--abort` puts back the exact tree the
//! update started from, reading it from `git` (DEC-0046).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use codebase_contract::{Date, Severity};
use codebase_model::CONTRACT_FILE;
use codebase_rules::{Evaluation, exit_code};
use codebase_template::{AnswersFile, ReferenceChange, TemplateError, rewrite_extends};
use codebase_update::{
    ConflictState, FindingState, KeyValues, LayerState, Markers, MigrationState, Outcome,
    OutcomeKind, PathState, Pending, ReferenceState, STATE_DIR, STATE_FILE, STATE_SCHEMA, Span,
    State, Status, StatusConflict, StatusKept, StatusLayer, Versions, codes, content_hash,
    find_markers, guide, marker_blocks,
};
use codebase_vcs::{dirty_paths, file_at, head_commit, stage_all, unstage_all};

use crate::check::{self, print_findings, system_today};
use crate::layers::Failure;
use crate::scaffold::{ANSWERS_FILE, LOCK_FILE, confined, io_error};
use crate::update::remove_file;

/// What `update` prints last when it stops on conflicts.
pub(crate) const NEXT_STEPS: &str = "Resolve the conflicts, then run `codebase update --continue`. Undo everything: `codebase update --abort`.";

/// What `update` prints after [`NEXT_STEPS`].
pub(crate) const HANDOFF_HINT: &str = "Hand off to an agent: `codebase update --handoff`.";

/// What `--handoff` prints when it has written the guide.
const HANDOFF_DONE: &str = "Wrote .codebase/update/GUIDE.md: give it to your agent.";

/// The guide, relative to the root of the repository.
const GUIDE_FILE: &str = ".codebase/update/GUIDE.md";

/// The three versions of the conflicted files, relative to the root of the repository.
const CONFLICTS_DIR: &str = ".codebase/update/conflicts";

/// The files `--continue` moves to the new version: they are never part of a resolution.
const BOOKKEEPING: [&str; 3] = [CONTRACT_FILE, LOCK_FILE, ANSWERS_FILE];

/// The kinds of conflict that leave markers in the file; the others leave nothing to look at,
/// so they stay listed until the update is finished.
const MARKED: [&str; 4] = ["lines", "add", "region-deleted", "region-missing"];

fn refuse(code: &'static str, what: String, why: &str, fix: &str) -> Failure {
    TemplateError::new(code, what, why, fix).into()
}

fn git_failure(error: codebase_vcs::GitError) -> Failure {
    Failure::Git(error)
}

fn span(range: codebase_update::LineRange) -> Span {
    let convert = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    Span {
        start: convert(range.start),
        end: convert(range.end),
    }
}

/// What the handoff needs to know of a conflicted file, besides the outcome.
pub(crate) struct Detail {
    /// The layers that produce the file.
    pub(crate) layers: Vec<String>,
    /// `O`, `W` and `N`; `None` for a version that does not exist or cannot be reproduced.
    pub(crate) versions: Versions,
}

/// What `update` knows when it stops on conflicts.
pub(crate) struct Stop<'a> {
    pub(crate) root: &'a Path,
    pub(crate) outcomes: &'a [Outcome],
    /// Every path the update wrote or removed, migrations included: `--abort` restores them
    /// and `--continue` does not take them for edits outside the update.
    pub(crate) migrated: Vec<String>,
    pub(crate) sidecars: Vec<String>,
    pub(crate) layers: Vec<LayerState>,
    pub(crate) lock_text: String,
    pub(crate) answers_text: String,
    pub(crate) extends: Vec<ReferenceState>,
    /// The steps of the migrations that changed something.
    pub(crate) migrations: Vec<MigrationState>,
    /// The details of the conflicted files, by path.
    pub(crate) details: BTreeMap<String, Detail>,
}

pub(crate) fn is_open_conflict(outcome: &Outcome) -> bool {
    outcome.kind == OutcomeKind::Conflict
        && outcome
            .conflict
            .as_ref()
            .is_some_and(|conflict| conflict.resolved.is_none())
}

fn read_bytes(root: &Path, path: &str) -> Result<Option<Vec<u8>>, Failure> {
    let full = root.join(path);
    match fs::read(&full) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error("read", &full, &error)),
    }
}

/// Writes `.codebase/update/state.json` (and a `.gitignore` that keeps the directory out of
/// the repository) for an update that stopped on conflicts.
pub(crate) fn write_state(stop: &Stop<'_>) -> Result<(), Failure> {
    let start = head_commit(stop.root).map_err(git_failure)?;
    let mut paths = Vec::new();
    let mut conflicts = Vec::new();
    for outcome in stop.outcomes {
        let open = is_open_conflict(outcome);
        let sha256 = match &outcome.content {
            codebase_update::Content::Write(bytes) => Some(content_hash(bytes)),
            codebase_update::Content::Remove => None,
            codebase_update::Content::Leave if open => {
                read_bytes(stop.root, &outcome.path)?.map(|bytes| content_hash(&bytes))
            }
            codebase_update::Content::Leave => continue,
        };
        let conflict = match (&outcome.conflict, open) {
            (Some(conflict), true) => {
                conflicts.push(outcome.path.clone());
                let detail = stop.details.get(&outcome.path);
                Some(ConflictState {
                    kind: conflict.kind.as_str().to_owned(),
                    lines: conflict.lines.iter().copied().map(span).collect(),
                    keys: conflict.keys.iter().map(|key| key.key.clone()).collect(),
                    layers: detail
                        .map(|detail| detail.layers.clone())
                        .unwrap_or_default(),
                    regions: conflict.regions.clone(),
                    values: conflict
                        .keys
                        .iter()
                        .map(|key| KeyValues {
                            key: key.key.clone(),
                            yours: key.yours.clone(),
                            upstream: key.theirs.clone(),
                        })
                        .collect(),
                    versions: detail.map(|detail| detail.versions.clone()),
                })
            }
            (Some(_) | None, _) => None,
        };
        paths.push(PathState {
            path: outcome.path.clone(),
            outcome: outcome.kind.as_str().to_owned(),
            ownership: outcome.ownership.as_str().to_owned(),
            conflict,
            sha256,
        });
    }
    paths.sort_by(|a, b| a.path.cmp(&b.path));
    conflicts.sort();
    let mut allowed = conflicts.clone();
    for path in &stop.migrated {
        if !paths.iter().any(|entry| &entry.path == path) && !allowed.contains(path) {
            allowed.push(path.clone());
        }
    }
    allowed.sort();
    let mut sidecars = stop.sidecars.clone();
    sidecars.sort();
    let state = State {
        schema: STATE_SCHEMA.to_owned(),
        start,
        layers: stop.layers.clone(),
        paths,
        allowed,
        conflicts,
        sidecars,
        pending: Pending {
            lock: stop.lock_text.clone(),
            answers: stop.answers_text.clone(),
            extends: stop.extends.clone(),
        },
        markers: Markers {
            yours: "yours".to_owned(),
            upstream: "upstream".to_owned(),
        },
        migrations: stop.migrations.clone(),
        findings: Vec::new(),
    };
    save(stop.root, &state)?;
    confined::write_required(stop.root, &format!("{STATE_DIR}/.gitignore"), b"*\n", false)
}

/// The state is never written through a link (MIS-0046).
fn save(root: &Path, state: &State) -> Result<(), Failure> {
    confined::write_required(root, STATE_FILE, state.to_json().as_bytes(), false)
}

/// `.codebase/update/` must be a real directory below real directories before `--continue`,
/// `--abort` or `--handoff` writes in it or removes it (MIS-0046).
fn require_state_dir(root: &Path) -> Result<(), Failure> {
    confined::require(root, &[STATE_FILE])
}

/// `update` with no flag while an update is pending.
pub(crate) fn refuse_when_pending(root: &Path) -> Result<(), Failure> {
    if !root.join(STATE_FILE).exists() {
        return Ok(());
    }
    Err(refuse(
        codes::PENDING,
        "an update is already in progress".to_owned(),
        "`.codebase/update/state.json` says an earlier `codebase update` stopped on conflicts; starting another would lose what it recorded",
        "finish it with `codebase update --continue`, undo it with `codebase update --abort`, or look at it with `codebase update --status`",
    ))
}

fn no_update() -> Failure {
    refuse(
        codes::NO_UPDATE,
        "No update in progress.".to_owned(),
        "`.codebase/update/state.json` does not exist, so there is nothing to continue or to abort",
        "run `codebase update` to start one",
    )
}

/// The pending state, `None` when there is none.
fn load(root: &Path) -> Result<Option<State>, Failure> {
    let path = root.join(STATE_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(refuse(
                codes::STATE,
                format!("cannot read `{STATE_FILE}`: {error}"),
                "the state of the update is what `--continue`, `--abort` and `--status` work from",
                "restore the repository with `git restore .`, remove the files `git status` lists as untracked, then delete `.codebase/update/`",
            )
            .invalid());
        }
    };
    State::parse(&text).map(Some).map_err(|why| {
        refuse(
            codes::STATE,
            format!("`{STATE_FILE}` is not a state of an update: {why}"),
            "the state of the update is what `--continue`, `--abort` and `--status` work from",
            "restore the repository with `git restore .`, remove the files `git status` lists as untracked, then delete `.codebase/update/`",
        )
        .invalid()
    })
}

fn current_dir() -> Result<std::path::PathBuf, Failure> {
    std::env::current_dir()
        .map_err(|error| Failure::message(format!("cannot find the current directory: {error}")))
}

// ----- --status -----

fn lines_text(spans: &[Span]) -> String {
    let parts: Vec<String> = spans
        .iter()
        .map(|span| {
            if span.end <= span.start {
                span.start.to_string()
            } else {
                format!("{}-{}", span.start, span.end)
            }
        })
        .collect();
    let single = matches!(spans, [one] if one.end <= one.start);
    format!(
        "{} {}",
        if single { "line" } else { "lines" },
        parts.join(", ")
    )
}

/// What is left to decide: the conflicts whose markers are still there, whose sidecar is still
/// there, or that leave nothing to look at.
fn open_conflicts(root: &Path, state: &State) -> Result<Vec<StatusConflict>, Failure> {
    let mut open = Vec::new();
    for path in &state.conflicts {
        let kind = state
            .path(path)
            .and_then(|entry| entry.conflict.as_ref())
            .map(|conflict| conflict.kind.clone())
            .unwrap_or_default();
        let text = read_bytes(root, path)?
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        let lines = marker_blocks(&find_markers(&text, &state.markers));
        let sidecar = state.sidecars.iter().any(|name| {
            name.strip_prefix(path.as_str())
                .is_some_and(|rest| rest == ".rej" || rest == ".upstream")
                && root.join(name).exists()
        });
        if !lines.is_empty() || sidecar || !MARKED.contains(&kind.as_str()) {
            open.push(StatusConflict {
                path: path.clone(),
                kind,
                lines,
            });
        }
    }
    Ok(open)
}

fn status_of(root: &Path, state: &State) -> Result<Status, Failure> {
    Ok(Status {
        schema: codebase_update::STATUS_SCHEMA.to_owned(),
        pending: true,
        layers: state
            .layers
            .iter()
            .map(|layer| StatusLayer {
                name: layer.name.clone(),
                from: layer.from.clone(),
                to: layer.to.clone(),
            })
            .collect(),
        conflicts: open_conflicts(root, state)?,
        allowed: state.allowed.clone(),
        kept: kept_in(&state.pending.answers),
        next: Some("codebase update --continue".to_owned()),
    })
}

/// The tables an answers file records as the owner's (MIS-0047); none when the text is not an
/// answers file: `--status` only reports.
fn kept_in(answers: &str) -> Vec<StatusKept> {
    AnswersFile::parse(answers)
        .map(|record| StatusKept::list(&record.kept))
        .unwrap_or_default()
}

/// `kept      tasks.fmt of codebase.toml: your table, recorded in .codebase/answers.toml`; while
/// an update is pending, `will be recorded` (F5 of the MIS-0047 review).
fn print_kept(kept: &[StatusKept], pending: bool) {
    let when = if pending {
        "will be recorded"
    } else {
        "recorded"
    };
    for entry in kept {
        println!(
            "{:<10}{} of {}: your table, {when} in {ANSWERS_FILE}",
            "kept", entry.key, entry.path
        );
    }
}

/// `codebase update --status [--json]`: read-only.
pub(crate) fn status(json: bool) -> ExitCode {
    match try_status(json) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => failure.report(),
    }
}

fn try_status(json: bool) -> Result<(), Failure> {
    let root = current_dir()?;
    let Some(state) = load(&root)? else {
        // The tables of `.codebase/answers.toml` kept as the owner's; none in a repository that
        // has no answers file.
        let kept = fs::read_to_string(root.join(ANSWERS_FILE))
            .map(|text| kept_in(&text))
            .unwrap_or_default();
        if json {
            print!(
                "{}",
                Status {
                    kept,
                    ..Status::none()
                }
                .to_json()
            );
        } else {
            println!("No update in progress.");
            print_kept(&kept, false);
        }
        return Ok(());
    };
    let status = status_of(&root, &state)?;
    if json {
        print!("{}", status.to_json());
        return Ok(());
    }
    let layers: Vec<String> = status
        .layers
        .iter()
        .map(|layer| {
            if layer.from == layer.to {
                format!("{} {} (unchanged)", layer.name, layer.from)
            } else {
                format!("{} {} → {}", layer.name, layer.from, layer.to)
            }
        })
        .collect();
    println!("Update in progress: {}", layers.join(", "));
    if status.conflicts.is_empty() {
        println!("No conflict is left to resolve.");
    } else {
        println!("Conflicts left: {}", status.conflicts.len());
        for conflict in &status.conflicts {
            let what = if conflict.lines.is_empty() {
                conflict.kind.clone()
            } else {
                lines_text(&conflict.lines)
            };
            println!("  {}  {what}", conflict.path);
        }
    }
    println!("Allowed to change: {}", status.allowed.join(", "));
    print_kept(&status.kept, true);
    println!("Next: codebase update --continue");
    println!("Undo everything: codebase update --abort");
    Ok(())
}

// ----- --continue -----

const SHOWN: usize = 20;

fn list(items: &[String]) -> String {
    let shown: Vec<&str> = items.iter().take(SHOWN).map(String::as_str).collect();
    let more = items.len().saturating_sub(shown.len());
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

/// The marker lines and the sidecars that are left, as `path:line` and `path`.
fn unresolved(root: &Path, state: &State) -> Result<Vec<String>, Failure> {
    let mut left = Vec::new();
    for path in &state.conflicts {
        let Some(bytes) = read_bytes(root, path)? else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for marker in find_markers(&text, &state.markers) {
            left.push(format!("{path}:{}", marker.line));
        }
    }
    for sidecar in &state.sidecars {
        if root.join(sidecar).exists() {
            left.push(format!("{sidecar} (delete it)"));
        }
    }
    Ok(left)
}

/// The text of a path as `git status --porcelain` prints it: C-style quoting when the name has
/// a quote, a backslash, a control character or, by default, a byte above 127.
fn unquote(text: &str) -> String {
    let Some(inner) = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return text.to_owned();
    };
    let mut bytes: Vec<u8> = Vec::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        match chars.next() {
            Some('n') => bytes.push(b'\n'),
            Some('t') => bytes.push(b'\t'),
            Some('r') => bytes.push(b'\r'),
            Some(digit @ '0'..='3') => {
                let mut value = digit.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    if let Some(next) = chars.peek().and_then(|c| c.to_digit(8)) {
                        value = value * 8 + next;
                        chars.next();
                    }
                }
                bytes.push(u8::try_from(value).unwrap_or(b'?'));
            }
            Some(other) => {
                let mut buffer = [0; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buffer).as_bytes());
            }
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A bookkeeping file is as the update left it when it is as it was at the start, or as
/// `--continue` writes it.
fn bookkeeping_untouched(root: &Path, state: &State, path: &str) -> Result<bool, Failure> {
    let now = read_bytes(root, path)?;
    let start = file_at(root, &state.start, path)
        .map_err(git_failure)?
        .map(|file| file.bytes);
    if now == start {
        return Ok(true);
    }
    let Some(now) = now else {
        return Ok(false);
    };
    let expected: Option<Vec<u8>> = match path {
        LOCK_FILE => Some(state.pending.lock.clone().into_bytes()),
        ANSWERS_FILE => Some(state.pending.answers.clone().into_bytes()),
        _ => match &start {
            Some(bytes) => {
                let text = String::from_utf8_lossy(bytes).into_owned();
                rewrite_extends(&text, &changes_of(state))
                    .ok()
                    .map(|rewritten| rewritten.text.into_bytes())
            }
            None => None,
        },
    };
    Ok(expected.as_ref() == Some(&now))
}

fn changes_of(state: &State) -> Vec<ReferenceChange> {
    state
        .pending
        .extends
        .iter()
        .map(|change| ReferenceChange {
            source: change.source.clone(),
            from: change.from.clone(),
            to: change.to.clone(),
        })
        .collect()
}

/// What changed in the tree that the update does not allow: a path outside `allowed` that is
/// not what the update wrote, and an untracked file that is not ignored.
fn outside(root: &Path, state: &State) -> Result<Vec<String>, Failure> {
    let allowed: BTreeSet<&str> = state.allowed.iter().map(String::as_str).collect();
    let written: BTreeSet<&str> = state.paths.iter().map(|p| p.path.as_str()).collect();
    let sidecars: BTreeSet<&str> = state.sidecars.iter().map(String::as_str).collect();
    let mut found: BTreeSet<String> = BTreeSet::new();

    for entry in &state.paths {
        if allowed.contains(entry.path.as_str()) {
            continue;
        }
        let now = read_bytes(root, &entry.path)?.map(|bytes| content_hash(&bytes));
        if now != entry.sha256 {
            found.insert(format!(
                "{} (changed after the update wrote it)",
                entry.path
            ));
        }
    }
    for path in BOOKKEEPING {
        if !allowed.contains(path) && !bookkeeping_untouched(root, state, path)? {
            found.insert(format!("{path} (changed; `--continue` writes it)"));
        }
    }
    let dirty = dirty_paths(root).map_err(git_failure)?;
    for line in dirty {
        let Some(rest) = line.get(3..) else {
            continue;
        };
        let untracked = line.starts_with("??");
        let name = unquote(rest.rsplit(" -> ").next().unwrap_or(rest));
        if allowed.contains(name.as_str())
            || written.contains(name.as_str())
            || sidecars.contains(name.as_str())
            || BOOKKEEPING.contains(&name.as_str())
        {
            continue;
        }
        found.insert(if untracked {
            format!("{name} (a new file)")
        } else {
            format!("{name} (edited)")
        });
    }
    Ok(found.into_iter().collect())
}

/// `codebase update --continue`.
pub(crate) fn finish(today: Option<Date>) -> ExitCode {
    match try_finish(today) {
        Ok(code) => code,
        Err(failure) => failure.report(),
    }
}

fn try_finish(today: Option<Date>) -> Result<ExitCode, Failure> {
    let root = current_dir()?;
    let Some(mut state) = load(&root)? else {
        return Err(no_update());
    };
    require_state_dir(&root)?;

    let left = unresolved(&root, &state)?;
    if !left.is_empty() {
        return Err(refuse(
            codes::UNRESOLVED,
            format!("the conflicts are not resolved: {}", list(&left)),
            "`codebase update --continue` refuses while a conflict marker (`<<<<<<< yours`, `=======`, `>>>>>>> upstream`) or a `.rej` or `.upstream` file is left; Codebase, not whoever edited the files, says when the update is finished",
            "edit each file at the line given, keep what you want and remove every marker line, delete the sidecars, then run `codebase update --continue` again",
        ));
    }
    let changed = outside(&root, &state)?;
    if !changed.is_empty() {
        return Err(refuse(
            codes::OUTSIDE,
            format!(
                "files outside what the update allows have changed: {}",
                list(&changed)
            ),
            "a resolution may only change the conflicted files and the files a finding of `codebase check` named (`allowed` in `.codebase/update/state.json`)",
            "undo those edits (`git checkout -- <path>` for a tracked file, delete a new one) and run `codebase update --continue` again, or `codebase update --abort`",
        ));
    }

    // The repository moves to the new version, from the texts the state holds; never through a
    // link the owner put in the place of a bookkeeping file (MIS-0046).
    confined::require(&root, &BOOKKEEPING)?;
    let changes = changes_of(&state);
    if !changes.is_empty() {
        let text = fs::read_to_string(root.join(CONTRACT_FILE))
            .map_err(|error| io_error("read", Path::new(CONTRACT_FILE), &error))?;
        let rewritten = rewrite_extends(&text, &changes).map_err(Failure::from)?;
        if rewritten.text != text {
            confined::write_required(&root, CONTRACT_FILE, rewritten.text.as_bytes(), false)?;
        }
    }
    confined::write_required(&root, LOCK_FILE, state.pending.lock.as_bytes(), false)?;
    confined::write_required(&root, ANSWERS_FILE, state.pending.answers.as_bytes(), false)?;

    // `check` reads the files `git` knows: stage them for the run, and put the index back.
    stage_all(&root).map_err(git_failure)?;
    let options = check::Options {
        strict: false,
        staged: false,
        format: check::Format::Text,
        delegates: false,
        today: today.or_else(system_today),
    };
    let evaluated = check::evaluate(&options);
    unstage_all(&root).map_err(git_failure)?;
    let evaluation = match evaluated {
        Ok(evaluation) => evaluation,
        Err(code) => return Ok(code),
    };

    if exit_code(&evaluation.findings, false) == 0 {
        if !evaluation.findings.is_empty() {
            print_findings(&evaluation, check::Format::Text);
        }
        fs::remove_dir_all(root.join(STATE_DIR))
            .map_err(|error| io_error("remove", Path::new(STATE_DIR), &error))?;
        println!(
            "✓ updated to {} · codebase check: conform",
            state.versions()
        );
        return Ok(ExitCode::SUCCESS);
    }

    print_findings(&evaluation, check::Format::Text);
    let named: Vec<String> = evaluation
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .filter_map(|finding| finding.path.clone())
        .collect();
    state.allow(named);
    state.findings = error_findings(&evaluation);
    save(&root, &state)?;
    println!(
        "The update is not finished: fix the findings above in the files `codebase update --status` allows, then run `codebase update --continue`. Undo everything: `codebase update --abort`."
    );
    Ok(ExitCode::from(1))
}

/// The errors of a run of `codebase check`, as the state keeps them for the guide.
fn error_findings(evaluation: &Evaluation) -> Vec<FindingState> {
    let mut errors: Vec<&codebase_model::Finding> = evaluation
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .collect();
    errors.sort_by(|a, b| a.order().cmp(&b.order()));
    errors
        .into_iter()
        .map(|finding| FindingState {
            rule: finding.rule.clone(),
            code: finding.code.clone(),
            path: finding.path.clone(),
            line: finding.line,
            message: finding.message.clone(),
            fix: finding.fix.clone(),
        })
        .collect()
}

// ----- --handoff -----

/// A path of the state that is safe to put under `conflicts/`: relative, no `..`.
fn is_plain_path(path: &str) -> bool {
    !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn bad_state(why: String) -> Failure {
    refuse(
        codes::STATE,
        format!("`{STATE_FILE}` is not a state of an update: {why}"),
        "the state of the update is what `--continue`, `--abort`, `--status` and `--handoff` work from",
        "restore the repository with `git restore .`, remove the files `git status` lists as untracked, then delete `.codebase/update/`",
    )
    .invalid()
}

/// `codebase update --handoff`: writes `.codebase/update/GUIDE.md` and the three versions of
/// every conflicted file under `.codebase/update/conflicts/`, all from the state.
pub(crate) fn handoff() -> ExitCode {
    match try_handoff() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => failure.report(),
    }
}

fn try_handoff() -> Result<(), Failure> {
    let root = current_dir()?;
    let Some(state) = load(&root)? else {
        return Err(no_update());
    };
    require_state_dir(&root)?;
    // Everything is checked before anything is written, `conflicts/` and the guide included:
    // neither is written or removed through a link (MIS-0046).
    match confined::inspect(&root, CONFLICTS_DIR) {
        Ok(confined::Entry::Absent | confined::Entry::Directory) => {}
        Ok(entry) => return Err(confined::refusal(CONFLICTS_DIR, &confined::why(entry))),
        Err(reason) => return Err(confined::refusal(CONFLICTS_DIR, &reason)),
    }
    confined::require(&root, &[GUIDE_FILE])?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for path in &state.conflicts {
        if !is_plain_path(path) {
            return Err(bad_state(format!(
                "the conflicted path `{path}` is not a path inside the repository"
            )));
        }
        let Some(versions) = state
            .path(path)
            .and_then(|entry| entry.conflict.as_ref())
            .and_then(|conflict| conflict.versions.as_ref())
        else {
            continue;
        };
        for (side, blob) in [
            ("base", &versions.base),
            ("yours", &versions.yours),
            ("upstream", &versions.upstream),
        ] {
            let Some(blob) = blob else {
                continue;
            };
            let bytes = blob.bytes().ok_or_else(|| {
                bad_state(format!("the {side} of `{path}` is not a well formed blob"))
            })?;
            files.push((format!("{CONFLICTS_DIR}/{path}/{side}"), bytes));
        }
    }
    let dir = root.join(CONFLICTS_DIR);
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error("remove", &dir, &error)),
    }
    for (path, bytes) in &files {
        confined::write_required(&root, path, bytes, false)?;
    }
    confined::write_required(&root, GUIDE_FILE, guide(&state).as_bytes(), false)?;
    println!("{HANDOFF_DONE}");
    Ok(())
}

// ----- --abort -----

/// Puts `path` back as it was at `start`. A path that is a link, or below one, is never
/// written or removed: it is left as it is with one line, and `Ok(false)` (MIS-0046).
fn restore(root: &Path, start: &str, path: &str) -> Result<bool, Failure> {
    if let Some(reason) = confined::why_not(root, path) {
        println!("{:<10}{path} ({reason})", "skipped");
        return Ok(false);
    }
    let full = root.join(path);
    let committed = file_at(root, start, path).map_err(|error| {
        refuse(
            codes::RESTORE,
            format!("cannot read `{path}` at the commit `{start}`: {}", error.message),
            "`--abort` puts back what `git` holds at the commit the update started from",
            "check that the commit is still in this repository (`git cat-file -t <commit>`), then run `codebase update --abort` again",
        )
    })?;
    match committed {
        Some(file) => {
            let now = read_bytes(root, path)?;
            if now.as_deref() != Some(file.bytes.as_slice()) {
                let existed = now.is_some();
                confined::write_required(root, path, &file.bytes, false)?;
                if file.executable && !existed {
                    make_executable(&full)?;
                }
            }
            Ok(true)
        }
        None => remove_file(root, &full).map(|()| true),
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), Failure> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = fs::metadata(path).map_err(|error| io_error("read", path, &error))?;
    let mut permissions = metadata.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    fs::set_permissions(path, permissions).map_err(|error| io_error("change", path, &error))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), Failure> {
    Ok(())
}

/// `codebase update --abort`.
pub(crate) fn abort() -> ExitCode {
    match try_abort() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => failure.report(),
    }
}

fn try_abort() -> Result<(), Failure> {
    let root = current_dir()?;
    let Some(state) = load(&root)? else {
        return Err(no_update());
    };
    require_state_dir(&root)?;
    let mut paths: BTreeSet<&str> = BTreeSet::new();
    paths.extend(state.paths.iter().map(|entry| entry.path.as_str()));
    paths.extend(state.conflicts.iter().map(String::as_str));
    paths.extend(state.allowed.iter().map(String::as_str));
    paths.extend(state.sidecars.iter().map(String::as_str));
    paths.extend(BOOKKEEPING);
    let mut restored = 0;
    for path in &paths {
        if restore(&root, &state.start, path)? {
            restored += 1;
        }
    }
    unstage_all(&root).map_err(git_failure)?;
    fs::remove_dir_all(root.join(STATE_DIR))
        .map_err(|error| io_error("remove", Path::new(STATE_DIR), &error))?;
    // `.codebase/` itself stays when the repository keeps `.codebase/answers.toml` there.
    println!(
        "Update undone: {} put back as they were at {}.",
        plural_files(restored),
        state.start.get(..7).unwrap_or(&state.start)
    );
    let left = dirty_paths(&root).map_err(git_failure)?;
    if !left.is_empty() {
        println!(
            "Not part of the update, left as they are: {}",
            list(
                &left
                    .iter()
                    .map(|line| line.trim().to_owned())
                    .collect::<Vec<_>>()
            )
        );
    }
    Ok(())
}

fn plural_files(count: usize) -> String {
    if count == 1 {
        "1 path".to_owned()
    } else {
        format!("{count} paths")
    }
}
