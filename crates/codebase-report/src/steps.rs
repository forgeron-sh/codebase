//! A workflow run as checks (DEC-0059, MIS-0052): one line per step instance, from one model.
//! Pure: no I/O, no clock. The binary gives the outcome of the run and the time; every
//! rendering (the final block, the live frame, the transition lines, the Markdown, the bodies
//! of the check runs) is a function of the model.
//!
//! The model holds no output of any task: what a task printed cannot reach a rendering. Every
//! text that comes from the contract or the plan has its control characters written `\u{..}`,
//! and the Markdown escapes the characters it treats as markup.

use std::collections::HashMap;

use serde_json::json;

use crate::OUTPUT_TEXT_MAX_CHARS;
use crate::checks::cut_chars;

/// How a task of an instance ended, as the summary of the run names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskEnd {
    Ok,
    Flaky,
    Failed,
    TimedOut,
    Skipped,
    Interrupted,
}

/// One task of an instance: what the check run lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskLine {
    pub id: String,
    pub state: TaskEnd,
    pub attempts: u32,
    pub duration_ms: u64,
    /// How its last failed attempt ended (`exit 101`, `could not be started`); empty when it
    /// did not fail.
    pub how: String,
}

/// Why an instance was skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    When,
    NotAffected,
    /// The platform id of the instance.
    Platform(String),
    /// The id of the step, or of the task, that blocked it.
    Blocked(String),
    AfterFailure,
}

/// How an instance ended, as the scheduler reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Success,
    Failure,
    TimedOut,
    Cancelled,
    Skipped(Why),
}

/// An instance that has ended, with what the model needs of the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub workflow: String,
    /// The id of the instance (`unit (linux)`).
    pub id: String,
    pub gate: bool,
    /// The positions, among the instances, of the instances it needs.
    pub needs: Vec<usize>,
    pub end: End,
    /// Success, and a task of it passed on a retry.
    pub flaky: bool,
    pub duration_ms: Option<u64>,
    pub tasks: Vec<TaskLine>,
}

/// What names the end of an instance: a task, or a needed step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Culprit {
    /// The first task that failed or timed out, and how it ended.
    Task { id: String, how: String },
    /// For a gate: the first needed instance that did not pass, and its conclusion word.
    Step { id: String, word: &'static str },
}

/// The final state of an instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub end: End,
    pub flaky: bool,
    pub gate: bool,
    pub duration_ms: Option<u64>,
    pub culprit: Option<Culprit>,
}

/// Where an instance is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    /// The ids of the needed instances that have not ended.
    Waiting(Vec<String>),
    /// `since_ms` is the time of the run at which its first task started.
    InProgress {
        done: usize,
        total: usize,
        since_ms: u64,
    },
    Done(Done),
}

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub workflow: String,
    pub id: String,
    pub status: Status,
    pub tasks: Vec<TaskLine>,
}

/// Whether a step that ended this way counts as passed for the steps that need it
/// (DEC-0057 6).
fn passes(end: &End) -> bool {
    matches!(
        end,
        End::Success | End::Skipped(Why::When | Why::NotAffected | Why::Platform(_))
    )
}

/// Where the steps are, by workflow and id, and the root of each chain of blocks already
/// followed: what makes the model of a long chain linear instead of quadratic (MIS-0065, NB-0102
/// N5). A step skipped because a step of its workflow blocked it is followed to the step that
/// started the chain: one that is not blocked that way (or is blocked by a task, which is no
/// step). A root is remembered once found, so it is asked for only after the steps of the chain
/// have ended: a step blocked by `by` ends after `by`.
#[derive(Clone, Debug)]
pub struct Resolver {
    positions: HashMap<String, HashMap<String, usize>>,
    roots: Vec<Option<usize>>,
}

impl Resolver {
    /// The positions of `steps`, which may still be waiting for their end: only their workflow
    /// and id are read here.
    #[must_use]
    pub fn new(steps: &[Ended]) -> Self {
        let mut positions: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for (index, step) in steps.iter().enumerate() {
            positions
                .entry(step.workflow.clone())
                .or_default()
                .entry(step.id.clone())
                .or_insert(index);
        }
        Self {
            positions,
            roots: vec![None; steps.len()],
        }
    }

    fn find(&self, workflow: &str, id: &str) -> Option<usize> {
        self.positions.get(workflow)?.get(id).copied()
    }

    /// The step that started the chain of blocks `start` is in (`start` itself when it is not
    /// blocked by a step of its workflow).
    fn root(&mut self, start: usize, steps: &[Ended]) -> usize {
        let mut path = Vec::new();
        let mut current = start;
        let root = loop {
            if let Some(Some(known)) = self.roots.get(current) {
                break *known;
            }
            let next = match steps.get(current) {
                Some(Ended {
                    workflow,
                    end: End::Skipped(Why::Blocked(by)),
                    ..
                }) => self.find(workflow, by).filter(|next| *next != current),
                Some(_) | None => None,
            };
            match next {
                // A cycle cannot come out of a plan; bound the walk anyway.
                Some(next) if path.len() <= steps.len() => {
                    path.push(current);
                    current = next;
                }
                Some(_) | None => break current,
            }
        };
        for step in path {
            if let Some(slot) = self.roots.get_mut(step) {
                *slot = Some(root);
            }
        }
        if let Some(slot) = self.roots.get_mut(current) {
            *slot = Some(root);
        }
        root
    }

    /// The `Done` of the instance at `index` of `steps`, which has ended.
    pub fn done(&mut self, index: usize, steps: &[Ended]) -> Done {
        let (end, flaky, gate, duration_ms, tasks, needs) = steps.get(index).map_or(
            (End::Cancelled, false, false, None, &[][..], &[][..]),
            |step| {
                (
                    step.end.clone(),
                    step.flaky,
                    step.gate,
                    step.duration_ms,
                    step.tasks.as_slice(),
                    step.needs.as_slice(),
                )
            },
        );
        let culprit =
            match (&end, gate) {
                (End::Failure, true) => {
                    let unpassed = needs
                        .iter()
                        .find(|need| steps.get(**need).is_some_and(|step| !passes(&step.end)))
                        .copied();
                    unpassed.and_then(|need| {
                        let root = self.root(need, steps);
                        steps.get(root).map(|root| Culprit::Step {
                            id: root.id.clone(),
                            word: word(&root.end),
                        })
                    })
                }
                (End::Failure, false) => tasks
                    .iter()
                    .find(|task| task.state == TaskEnd::Failed)
                    .map(|task| Culprit::Task {
                        id: task.id.clone(),
                        how: task.how.clone(),
                    }),
                (End::TimedOut, _) => tasks
                    .iter()
                    .find(|task| task.state == TaskEnd::TimedOut)
                    .map(|task| Culprit::Task {
                        id: task.id.clone(),
                        how: task.how.clone(),
                    }),
                (End::Skipped(Why::Blocked(by)), _) => self.behind(index, by, steps),
                (End::Success | End::Cancelled | End::Skipped(_), _) => None,
            };
        Done {
            end,
            flaky,
            gate,
            duration_ms,
            culprit,
        }
    }

    /// The failure behind a step blocked by `by`, when `by` is itself blocked: the step that
    /// failed or timed out at the start of the chain, or the task that blocked its first step.
    /// `None` when `by` is the failure (the step already names it) or is no step.
    fn behind(&mut self, index: usize, by: &str, steps: &[Ended]) -> Option<Culprit> {
        let workflow = &steps.get(index)?.workflow;
        let blocker = self
            .find(workflow, by)
            .filter(|blocker| *blocker != index)?;
        let root = steps.get(self.root(blocker, steps))?;
        let (id, word) = match &root.end {
            End::Failure | End::TimedOut => (root.id.clone(), word(&root.end)),
            End::Skipped(Why::Blocked(task)) => (task.clone(), "failure"),
            End::Success | End::Cancelled | End::Skipped(_) => return None,
        };
        (id != by).then_some(Culprit::Step { id, word })
    }
}

/// The `Done` of the instance at `index` of `steps`, which has ended. For each of many steps,
/// use a [`Resolver`] or [`instances`]: this one reads every step.
#[must_use]
pub fn done_of(index: usize, steps: &[Ended]) -> Done {
    Resolver::new(steps).done(index, steps)
}

/// The model of a finished run: one instance per step, in the order given.
#[must_use]
pub fn instances(steps: &[Ended]) -> Vec<Instance> {
    let mut resolver = Resolver::new(steps);
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| Instance {
            workflow: step.workflow.clone(),
            id: step.id.clone(),
            status: Status::Done(resolver.done(index, steps)),
            tasks: step.tasks.clone(),
        })
        .collect()
}

/// The GitHub conclusion word of an end.
#[must_use]
pub fn word(end: &End) -> &'static str {
    match end {
        End::Success => "success",
        End::Failure => "failure",
        End::TimedOut => "timed_out",
        End::Cancelled => "cancelled",
        End::Skipped(_) => "skipped",
    }
}

/// The mark of a status: `✓ ✗ - ! * .`.
#[must_use]
pub fn mark(status: &Status) -> char {
    match status {
        Status::Queued | Status::Waiting(_) => '.',
        Status::InProgress { .. } => '*',
        Status::Done(done) => match done.end {
            End::Success => '✓',
            End::Failure | End::TimedOut => '✗',
            End::Cancelled => '!',
            End::Skipped(_) => '-',
        },
    }
}

/// `text` with every control character written `\u{..}`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// `text` escaped for a Markdown table cell, the title or the summary of a check run: what
/// GitHub would interpret in the text of the contract (step ids, workflow names), never in a
/// task's output (MIS-0065, NB-0102 N3). A backslash goes before `|`, a backtick, `*`, `_`, `<`,
/// `>`, `[`, `]`, `\`, `&`, `~` and `@` (a mention), before a `#` that starts a word (a heading,
/// an issue), before the `:` of `://` (a bare URL is a link) and before the `.` of a `www.` that
/// starts a word.
fn escape_md(text: &str) -> String {
    let chars: Vec<char> = escape(text).chars().collect();
    let word_start = |at: usize| {
        at.checked_sub(1)
            .and_then(|before| chars.get(before))
            .is_none_or(|c| !c.is_alphanumeric())
    };
    let mut out = String::with_capacity(text.len());
    for (at, c) in chars.iter().copied().enumerate() {
        let special = match c {
            '|' | '`' | '*' | '_' | '<' | '>' | '[' | ']' | '\\' | '&' | '~' | '@' => true,
            '#' => word_start(at),
            ':' => chars.get(at + 1) == Some(&'/') && chars.get(at + 2) == Some(&'/'),
            '.' => {
                at >= 3
                    && chars.get(at - 3..at).is_some_and(|before| {
                        before
                            .iter()
                            .collect::<String>()
                            .eq_ignore_ascii_case("www")
                    })
                    && word_start(at - 3)
            }
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn reason(why: &Why) -> String {
    match why {
        Why::When => "when is false".to_owned(),
        Why::NotAffected => "not affected".to_owned(),
        Why::Platform(id) => format!("platform {}", escape(id)),
        Why::Blocked(by) => format!("blocked by {}", escape(by)),
        Why::AfterFailure => "after a failure".to_owned(),
    }
}

/// Whether the instance is a step that succeeded and whose tasks were all restored from the
/// cache (`ok` with no attempt, DEC-0063 1). A gate has no task: never cached.
fn cached(instance: &Instance) -> bool {
    matches!(
        &instance.status,
        Status::Done(Done {
            end: End::Success,
            gate: false,
            ..
        })
    ) && !instance.tasks.is_empty()
        && instance
            .tasks
            .iter()
            .all(|task| task.state == TaskEnd::Ok && task.attempts == 0)
}

fn after(done: &Done) -> String {
    duration_text(done.duration_ms.unwrap_or(0))
}

/// What follows the colon of the phrase of an instance that has ended, with its control
/// characters escaped.
fn detail_of(done: &Done) -> String {
    match (&done.end, &done.culprit) {
        (End::Success, _) if done.flaky => "flaky".to_owned(),
        (End::Success | End::Cancelled, _) => String::new(),
        (End::Failure | End::TimedOut, Some(Culprit::Task { id, how })) => {
            if how.is_empty() || done.end == End::TimedOut {
                escape(id)
            } else {
                format!("{} {}", escape(id), escape(how))
            }
        }
        (End::Failure | End::TimedOut, Some(Culprit::Step { id, word })) => {
            format!("{} {word}", escape(id))
        }
        (End::Failure | End::TimedOut, None) => String::new(),
        (End::Skipped(why), Some(Culprit::Step { id, word })) => {
            format!("{} ({} {word})", reason(why), escape(id))
        }
        (End::Skipped(why), _) => reason(why),
    }
}

/// The phrase of an instance, at time `now_ms` of the run (only an instance in progress reads
/// it).
#[must_use]
pub fn phrase(instance: &Instance, now_ms: u64) -> String {
    match &instance.status {
        Status::Queued => "queued".to_owned(),
        Status::Waiting(ids) => {
            let ids: Vec<String> = ids.iter().map(|id| escape(id)).collect();
            format!("waiting for {}", ids.join(", "))
        }
        Status::InProgress {
            done,
            total,
            since_ms,
        } => format!(
            "in progress: {done} of {total} tasks, {}",
            duration_text(now_ms.saturating_sub(*since_ms))
        ),
        Status::Done(done) => {
            let detail = detail_of(done);
            let with = |head: String| {
                if detail.is_empty() {
                    head
                } else {
                    format!("{head}: {detail}")
                }
            };
            match &done.end {
                End::Success => match (done.gate, done.duration_ms) {
                    (false, Some(ms)) if done.flaky => {
                        format!("successful in {} (flaky)", duration_text(ms))
                    }
                    (false, Some(ms)) if cached(instance) => {
                        format!("successful in {} (cached)", duration_text(ms))
                    }
                    (false, Some(ms)) => format!("successful in {}", duration_text(ms)),
                    (true, _) | (false, None) => "successful".to_owned(),
                },
                End::Failure if done.gate => with("failing".to_owned()),
                End::Failure => with(format!("failing after {}", after(done))),
                End::TimedOut => with(format!("timed out after {}", after(done))),
                End::Cancelled => match done.duration_ms {
                    Some(ms) => format!("cancelled after {}", duration_text(ms)),
                    None => "cancelled".to_owned(),
                },
                End::Skipped(_) => with("skipped".to_owned()),
            }
        }
    }
}

fn plain_line(instance: &Instance, now_ms: u64) -> (char, String) {
    (
        mark(&instance.status),
        format!(
            " {} / {}  {}",
            escape(&instance.workflow),
            escape(&instance.id),
            phrase(instance, now_ms)
        ),
    )
}

/// `<mark> <workflow> / <instance>  <phrase>`, control characters escaped.
#[must_use]
pub fn line(instance: &Instance, now_ms: u64) -> String {
    let (mark, rest) = plain_line(instance, now_ms);
    format!("{mark}{rest}")
}

fn counts(instances: &[Instance]) -> [usize; 4] {
    let mut counts = [0_usize; 4];
    for instance in instances {
        if let Status::Done(done) = &instance.status {
            let slot = match done.end {
                End::Success => 0,
                End::Failure | End::TimedOut => 1,
                End::Skipped(_) => 2,
                End::Cancelled => 3,
            };
            if let Some(count) = counts.get_mut(slot) {
                *count += 1;
            }
        }
    }
    counts
}

/// The totals line: `<n> checks: <a> successful, <b> failing, <c> skipped, <d> cancelled`.
#[must_use]
pub fn totals(instances: &[Instance]) -> String {
    let [ok, failing, skipped, cancelled] = counts(instances);
    format!(
        "{} checks: {ok} successful, {failing} failing, {skipped} skipped, {cancelled} cancelled",
        instances.len()
    )
}

/// The final block: one line per instance, then the totals line, each ended by a newline.
#[must_use]
pub fn final_block(instances: &[Instance]) -> String {
    let mut out = String::new();
    for instance in instances {
        out.push_str(&line(instance, 0));
        out.push('\n');
    }
    out.push_str(&totals(instances));
    out.push('\n');
    out
}

/// The line printed on standard error when an instance starts.
#[must_use]
pub fn start_line(instance: &Instance) -> String {
    format!(
        "codebase: {} / {}: in progress\n",
        escape(&instance.workflow),
        escape(&instance.id)
    )
}

/// The line printed on standard error when an instance ends.
#[must_use]
pub fn end_line(instance: &Instance) -> String {
    format!(
        "codebase: {} / {}: {}\n",
        escape(&instance.workflow),
        escape(&instance.id),
        phrase(instance, 0)
    )
}

fn sgr(mark: char) -> &'static str {
    match mark {
        '✓' => "\u{1b}[32m",
        '✗' => "\u{1b}[31m",
        '!' => "\u{1b}[33m",
        '*' => "\u{1b}[36m",
        _ => "\u{1b}[2m",
    }
}

/// The lines of the live block, each cut to `width - 1` display columns (wide characters take
/// 2, combining ones 0), without a newline.
#[must_use]
pub fn frame(instances: &[Instance], now_ms: u64, width: usize, colour: bool) -> Vec<String> {
    frame_rows(instances, now_ms, width, usize::MAX, colour)
}

/// The live block for a terminal of `width` columns that gives it `rows` lines (MIS-0065): as
/// [`frame`] when every instance has a line; else the lines of the instances that are not done
/// come first, then the last ones done, in the order of the plan, and a last line says
/// `... n more`. Never more than `rows` lines.
#[must_use]
pub fn frame_rows(
    instances: &[Instance],
    now_ms: u64,
    width: usize,
    rows: usize,
    colour: bool,
) -> Vec<String> {
    let keep = width.saturating_sub(1);
    let line_of = |instance: &Instance| {
        let (mark, rest) = plain_line(instance, now_ms);
        let (text, _) = crate::width::cut(std::iter::once(mark).chain(rest.chars()), keep);
        let mut chars = text.chars();
        match chars.next() {
            None => String::new(),
            Some(c) if colour => format!("{}{c}\u{1b}[0m{}", sgr(c), chars.as_str()),
            Some(_) => text,
        }
    };
    if instances.len() <= rows {
        return instances.iter().map(line_of).collect();
    }
    if rows == 0 {
        return Vec::new();
    }
    let room = rows - 1;
    let is_done = |at: &usize| {
        instances
            .get(*at)
            .is_some_and(|instance| matches!(instance.status, Status::Done(_)))
    };
    let (done, open): (Vec<usize>, Vec<usize>) = (0..instances.len()).partition(is_done);
    let mut shown: Vec<usize> = if open.len() >= room {
        open.into_iter().take(room).collect()
    } else {
        let older = done.len().saturating_sub(room - open.len());
        open.into_iter()
            .chain(done.into_iter().skip(older))
            .collect()
    };
    shown.sort_unstable();
    let more = instances.len() - shown.len();
    let mut lines: Vec<String> = shown
        .iter()
        .filter_map(|at| instances.get(*at))
        .map(line_of)
        .collect();
    lines.push(crate::width::cut(format!("... {more} more").chars(), keep).0);
    lines
}

fn word_of(status: &Status) -> &'static str {
    match status {
        Status::Queued | Status::Waiting(_) => "queued",
        Status::InProgress { .. } => "in_progress",
        Status::Done(done) => word(&done.end),
    }
}

fn row(instance: &Instance) -> String {
    let (duration, detail) = match &instance.status {
        Status::Done(done) => (
            done.duration_ms.map(duration_text).unwrap_or_default(),
            detail_of(done),
        ),
        Status::Queued | Status::Waiting(_) | Status::InProgress { .. } => {
            (String::new(), phrase(instance, 0))
        }
    };
    format!(
        "| {} | {} | {} | {} | {} |\n",
        mark(&instance.status),
        escape_md(&instance.id),
        if cached(instance) {
            "success (cached)"
        } else {
            word_of(&instance.status)
        },
        duration,
        escape_md(&detail)
    )
}

fn heading(workflow: &str) -> String {
    format!(
        "### {}\n\n| | Check | Conclusion | Duration | Detail |\n| --- | --- | --- | --- | --- |\n",
        escape_md(workflow)
    )
}

/// The Markdown of the final block, at most `max_bytes` bytes: a heading and a table per
/// workflow. Past the limit, rows are dropped from the end and a last row says how many; a
/// limit below the first heading and that row still gives both.
#[must_use]
pub fn markdown(instances: &[Instance], max_bytes: usize) -> String {
    // `acc` holds the tables with no closing line; `ends[k]` is its length once `k` rows are in.
    let mut acc = String::new();
    let mut ends: Vec<usize> = Vec::with_capacity(instances.len() + 1);
    let mut current: Option<&str> = None;
    for (index, instance) in instances.iter().enumerate() {
        if current != Some(instance.workflow.as_str()) {
            if current.is_some() {
                acc.push('\n');
            }
            acc.push_str(&heading(&instance.workflow));
            current = Some(instance.workflow.as_str());
            if index == 0 {
                ends.push(acc.len());
            }
        }
        acc.push_str(&row(instance));
        ends.push(acc.len());
    }
    let total = instances.len();
    let cut_row = |left: usize| format!("| … |  |  |  | {left} more checks not shown |\n");
    let fits = |kept: usize| {
        let end = ends.get(kept).copied().unwrap_or(0);
        let extra = if kept < total {
            cut_row(total - kept).len()
        } else {
            0
        };
        end + extra + 1
    };
    let Some(kept) = (0..=total).rev().find(|kept| fits(*kept) <= max_bytes) else {
        // Below the size of the heading: the heading and the row that says how many, past
        // the limit, rather than an empty report (MIS-0060).
        return instances.first().map_or_else(String::new, |first| {
            format!("{}{}\n", heading(&first.workflow), cut_row(total))
        });
    };
    let end = ends.get(kept).copied().unwrap_or(0);
    let mut out = acc.get(..end).unwrap_or_default().to_owned();
    if kept < total {
        out.push_str(&cut_row(total - kept));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// A check run to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRunBody {
    /// The name of the check run.
    pub name: String,
    /// The JSON body of `POST /repos/{owner}/{repo}/check-runs`.
    pub body: String,
    /// The positions, in the instances given, of the instances it reports.
    pub instances: Vec<usize>,
}

/// The most instances that get a check run each.
pub const MAX_CHECK_RUNS: usize = 50;

/// The room the Markdown table of a check run has: below the 65,535 characters of F3, bytes
/// counted.
const TABLE_MAX_BYTES: usize = 60_000;

fn state_word(state: TaskEnd) -> &'static str {
    match state {
        TaskEnd::Ok => "ok",
        TaskEnd::Flaky => "flaky",
        TaskEnd::Failed => "failed",
        TaskEnd::TimedOut => "timed out",
        TaskEnd::Skipped => "skipped",
        TaskEnd::Interrupted => "interrupted",
    }
}

fn summary_of(instance: &Instance) -> String {
    if instance.tasks.is_empty() {
        return "no task".to_owned();
    }
    let lines: Vec<String> = instance
        .tasks
        .iter()
        .map(|task| {
            let attempts = if task.attempts == 1 {
                "1 attempt".to_owned()
            } else if task.attempts == 0 && task.state == TaskEnd::Ok {
                "cached".to_owned()
            } else {
                format!("{} attempts", task.attempts)
            };
            format!(
                "- {}: {}, {attempts}, {}",
                escape_md(&task.id),
                state_word(task.state),
                duration_text(task.duration_ms)
            )
        })
        .collect();
    lines.join("\n")
}

fn completed(name: &str, head_sha: &str, conclusion: &str, title: &str, summary: &str) -> String {
    serde_json::to_string(&json!({
        "name": name,
        "head_sha": head_sha,
        "status": "completed",
        "conclusion": conclusion,
        "output": {
            "title": title,
            "summary": cut_chars(summary, OUTPUT_TEXT_MAX_CHARS),
        },
    }))
    .unwrap_or_default()
}

/// The bodies of the completed check runs of a finished run for commit `head_sha`: one per
/// instance, and, past [`MAX_CHECK_RUNS`] instances, one per workflow whose summary is its
/// table. Never a line of a task's output.
#[must_use]
pub fn check_runs(instances: &[Instance], head_sha: &str) -> Vec<CheckRunBody> {
    let done: Vec<(usize, &Instance)> = instances
        .iter()
        .enumerate()
        .filter(|(_, instance)| matches!(instance.status, Status::Done(_)))
        .collect();
    if done.len() <= MAX_CHECK_RUNS {
        return done
            .into_iter()
            .map(|(position, instance)| {
                let name = format!("{} / {}", escape(&instance.workflow), escape(&instance.id));
                let body = completed(
                    &name,
                    head_sha,
                    word_of(&instance.status),
                    &escape_md(&phrase(instance, 0)),
                    &summary_of(instance),
                );
                CheckRunBody {
                    name,
                    body,
                    instances: vec![position],
                }
            })
            .collect();
    }
    let mut workflows: Vec<&str> = Vec::new();
    for (_, instance) in &done {
        if !workflows.contains(&instance.workflow.as_str()) {
            workflows.push(instance.workflow.as_str());
        }
    }
    workflows
        .into_iter()
        .map(|workflow| {
            let members: Vec<&(usize, &Instance)> = done
                .iter()
                .filter(|(_, instance)| instance.workflow == workflow)
                .collect();
            let own: Vec<Instance> = members
                .iter()
                .map(|(_, instance)| (*instance).clone())
                .collect();
            let [_, failing, _, cancelled] = counts(&own);
            let conclusion = if failing > 0 {
                "failure"
            } else if cancelled > 0 {
                "cancelled"
            } else {
                "success"
            };
            let name = escape(workflow);
            let body = completed(
                &name,
                head_sha,
                conclusion,
                &totals(&own),
                &markdown(&own, TABLE_MAX_BYTES),
            );
            CheckRunBody {
                name,
                body,
                instances: members.iter().map(|(position, _)| *position).collect(),
            }
        })
        .collect()
}

/// A duration as the summary of the run writes it: rounded to 100 ms, `1.2s`.
#[must_use]
pub fn duration_text(duration_ms: u64) -> String {
    let tenths = duration_ms.saturating_add(50) / 100;
    format!("{}.{}s", tenths / 10, tenths % 10)
}
