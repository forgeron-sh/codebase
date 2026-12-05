//! The result of a run as a JSON document, `codebase-run/1` (MIS-0041): what `codebase run
//! --json <file>` writes. One entry per line of the summary, in its order, with the end of each
//! attempt and, for a task with `reports`, the outcome of each test its JUnit reports name.
//!
//! The document is built from the scheduler's [`Outcome`] and what the binary saw (the end of
//! each attempt, the tests); nothing here reads a file or a clock. `duration_ms` and
//! `waited_ms` are the only fields that vary between two runs of the same plan.

use codebase_diagnostic::Diagnostic;
use schemars::JsonSchema;
use serde::Serialize;

use crate::types::{
    AttemptEnd, Blocker, Millis, Outcome, Skip, State, StepReport, StepSkip, StepState,
};

/// The `schema` of the document.
pub const RUN_SCHEMA: &str = "codebase-run/1";

/// A run, as `codebase run --json` writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct RunDocument {
    /// Always `codebase-run/1`.
    pub schema: String,
    /// The targets, as given on the command line.
    pub targets: Vec<String>,
    /// The exit status of the run (`docs/run.md`, "Exit codes").
    pub exit_code: u8,
    /// Ctrl-C (or, on Unix, `SIGTERM` or `SIGHUP`) stopped the run.
    pub interrupted: bool,
    /// The totals of the summary.
    pub totals: Totals,
    /// One per line of the summary, in its order: the built-in steps first, then the tasks in
    /// the order of the plan.
    pub tasks: Vec<TaskResult>,
    /// The steps of the workflows of the targets that have a table step or a `needs`, in the
    /// order of the plan; absent when no target is such a workflow (MIS-0050).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepResult>,
}

impl RunDocument {
    /// Sets `title` of each step, in the order of `steps`.
    pub fn set_step_titles(&mut self, titles: &[String]) {
        for (step, title) in self.steps.iter_mut().zip(titles) {
            step.title = Some(title.clone());
        }
    }

    /// Sets `cache` of each task, in the order of `tasks` (MIS-0055): `None` for a task the
    /// cache did not concern. Never called with the cache off, so no `cache` is written.
    pub fn set_cache(&mut self, results: &[Option<CacheResult>]) {
        for (task, result) in self.tasks.iter_mut().zip(results) {
            task.cache = result.clone();
        }
    }

    /// Sets `ready_ms` of each task, in the order of `tasks` (MIS-0122): the time a service took
    /// to be ready, `None` for any other task.
    pub fn set_ready_ms(&mut self, ready: &[Option<Millis>]) {
        for (task, ready) in self.tasks.iter_mut().zip(ready) {
            task.ready_ms = *ready;
        }
    }

    /// Sets `diagnostics` of each task, in the order of `tasks` (MIS-0098): what the engine of a
    /// task said, parsed. A task with none writes no field.
    pub fn set_diagnostics(&mut self, diagnostics: Vec<Vec<Diagnostic>>) {
        for (task, found) in self.tasks.iter_mut().zip(diagnostics) {
            task.diagnostics = found;
        }
    }

    /// Sets `posted` of each step, in the order of `steps`.
    pub fn set_step_posted(&mut self, posted: &[bool]) {
        for (step, posted) in self.steps.iter_mut().zip(posted) {
            step.posted = Some(*posted);
        }
    }
}

/// What the cache did for a task (DEC-0063).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CacheStatus {
    /// The result was restored: no process ran.
    Hit,
    /// The key was looked up and not found: the task ran. With a `reason`, nothing was stored.
    Miss,
    /// The cache was on but not used for this run (`--observe`); `reason` says why.
    Off,
    /// The task can never be cached; `reason` says why.
    Uncacheable,
}

/// The `cache` of a task, present only when the cache was on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CacheResult {
    pub status: CacheStatus,
    /// The key of the task (lower-case hex), for `hit` and `miss`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Why nothing was stored (`miss`), or why the task is not cached (`off`, `uncacheable`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// For a `miss`: why the key is not the one of the task's last record in this worktree, as
    /// `--summarize` says it (`input packages/a/src/in.txt changed (9c1e… → 41ab…)`, or
    /// `no earlier record`) (MIS-0056).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss: Option<String>,
}

impl CacheResult {
    /// The same result with the detail of a miss.
    #[must_use]
    pub fn with_miss(mut self, miss: Option<String>) -> Self {
        self.miss = miss;
        self
    }

    /// A hit on `key`.
    #[must_use]
    pub fn hit(key: &str) -> Self {
        Self {
            status: CacheStatus::Hit,
            key: Some(key.to_owned()),
            reason: None,
            miss: None,
        }
    }

    /// A miss on `key`: the task ran; `not_stored` says why its result was not stored, when it
    /// was not.
    #[must_use]
    pub fn miss(key: &str, not_stored: Option<&str>) -> Self {
        Self {
            status: CacheStatus::Miss,
            key: Some(key.to_owned()),
            reason: not_stored.map(str::to_owned),
            miss: None,
        }
    }

    /// A task that is never cached, for `reason`.
    #[must_use]
    pub fn uncacheable(reason: &str) -> Self {
        Self {
            status: CacheStatus::Uncacheable,
            key: None,
            reason: Some(reason.to_owned()),
            miss: None,
        }
    }

    /// A run that does not use the cache, for `reason`.
    #[must_use]
    pub fn off(reason: &str) -> Self {
        Self {
            status: CacheStatus::Off,
            key: None,
            reason: Some(reason.to_owned()),
            miss: None,
        }
    }
}

/// The final state of a step (DEC-0057 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepStateName {
    /// Every task of it ended `ok` or `flaky`, or it is a gate whose needed steps all passed.
    Success,
    /// A task of it failed, or it is a gate one of whose needed steps did not pass.
    Failure,
    /// A task of it timed out and none failed otherwise.
    TimedOut,
    /// The run was interrupted before it ended.
    Cancelled,
    /// It did not run: `reason` says why.
    Skipped,
}

/// Why a step was skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepReason {
    /// A step it needs does not count as passed, or a task it waits for failed: `by` says which.
    Blocked,
    /// The run stopped starting tasks after a failure elsewhere.
    AfterFailure,
    /// No task of it is affected (`--affected`): it counts as passed.
    NotAffected,
    /// Its `when` is false for this instance: it counts as passed.
    When,
    /// The instance is for another platform than the run's: it counts as passed.
    Platform,
}

/// What blocked a step: a step of its workflow, or a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ByKind {
    Step,
    Task,
}

/// One step of a workflow, as it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct StepResult {
    pub workflow: String,
    /// A string step's text, a table step's `id`.
    pub id: String,
    /// `targets = []`: no task, its state comes from the steps it needs.
    pub gate: bool,
    pub state: StepStateName,
    /// The conclusion of its check run, GitHub's word (MIS-0052): the same value as `state`.
    /// Optional in the schema, so that a document written before it still validates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conclusion: Option<StepStateName>,
    /// The phrase of the report (`failing after 31.0s: x#clippy exit 101`); set by the binary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// With `--checks github`: whether its check run was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted: Option<bool>,
    /// A task of it passed on a retry (state `success` only); absent otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flaky: bool,
    /// Why it was skipped, for a skipped step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<StepReason>,
    /// What blocked it, for `reason` `blocked`: the id of a step of the workflow, or of a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Whether `by` is a step or a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_kind: Option<ByKind>,
    /// The ids of the tasks it holds (built-in steps included), in the order of the plan.
    pub tasks: Vec<String>,
    /// From the first start of a task of it to the last end; absent for a gate and for a step
    /// no task of which started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<Millis>,
}

/// The totals line of the summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Totals {
    pub tasks: usize,
    pub ok: usize,
    pub flaky: usize,
    pub failed: usize,
    pub timed_out: usize,
    pub skipped: usize,
    pub interrupted: usize,
}

/// The final state of a task, as the summary names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StateName {
    Ok,
    /// It failed, then passed on a retry.
    Flaky,
    Failed,
    TimedOut,
    Skipped,
    /// It was running when Ctrl-C or `--fail-fast` stopped it.
    Interrupted,
    /// A service stopped because nothing needs it any more (DEC-0080). It counts as passed,
    /// and in `totals.ok`.
    Stopped,
}

/// How one attempt ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum End {
    /// It exited with status 0.
    Ok,
    /// It exited with another status.
    Exit { code: i64 },
    /// A signal ended it (Unix).
    Signal { signal: i64 },
    /// It failed another way: the text says how.
    Failed { detail: String },
    /// Its timeout elapsed and it was stopped.
    TimedOut,
    /// `--fail-fast` or Ctrl-C stopped it.
    Stopped,
    /// It could not be started: why, in one line.
    NotStarted { reason: String },
}

/// One attempt of a task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Attempt {
    /// From 1.
    pub attempt: u32,
    pub end: End,
}

/// Why a skipped task never started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Skipped {
    /// It needs, directly or not, the task `by`, which failed or timed out.
    Blocked { by: String },
    /// A step it waits for, `step` (the id of a step of the workflow of the task), does not
    /// count as passed.
    BlockedByStep { step: String },
    /// The run stopped starting tasks after `by` failed.
    AfterFailure { by: String },
    /// The run was interrupted before it started.
    AfterInterrupt,
}

/// One line of the summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TaskResult {
    /// `<project>#<task>`, or the id of a built-in step (`codebase:check`).
    pub id: String,
    /// The project; absent for a built-in step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The name of the task (of a built-in step, its id).
    pub task: String,
    pub state: StateName,
    /// The attempts started: 0 for a skipped task and for a task whose result was restored from the cache (`ok` with 0 attempts, `cache.status` `hit`).
    pub attempts: u32,
    /// How each attempt ended, in order.
    pub ends: Vec<Attempt>,
    /// Why it did not start, for a skipped task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<Skipped>,
    /// From the start of its first attempt to the end of its last; 0 when it never started.
    pub duration_ms: Millis,
    /// The time it waited for a slot of its class; absent when it did not wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited_ms: Option<Millis>,
    /// The class it waited for (for a skipped task, the one it was waiting for when the run
    /// stopped); absent when it did not wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_for: Option<String>,
    /// For a service that became ready: the time from its start to ready; absent for any other
    /// task (MIS-0122).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_ms: Option<Millis>,
    /// The JUnit reports of a task with `reports` and the tests they name; absent for a task
    /// without `reports`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<Tests>,
    /// What the cache did for it; absent when the cache was off (MIS-0055).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheResult>,
    /// What the engine of a task made from an engine said, as `codebase-diagnostic/1`
    /// diagnostics (MIS-0098); absent for any other task and when it said nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// What became of a report file, or of a glob, in one attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// It was this attempt's and was read.
    Read,
    /// It was older than the attempt, or the same as a file read for an earlier attempt: not
    /// read, not counted.
    Stale,
    /// It could not be read or parsed, a limit was reached, or the glob matched nothing.
    Error,
}

/// A report file (or, for a glob that matched nothing or that matched too many, the glob)
/// of one attempt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ReportFile {
    /// Relative to the root of the repository, with `/`.
    pub path: String,
    pub attempt: u32,
    pub status: ReportStatus,
    /// Why, for an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The code of the error (`docs/run.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// The outcome of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TestOutcome {
    Passed,
    /// A `<failure>` or an `<error>`.
    Failed,
    Skipped,
    /// It failed and then passed, inside one report or across the attempts of the task.
    Flaky,
}

/// The outcome of a test in one attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TestAttempt {
    pub attempt: u32,
    pub outcome: TestOutcome,
}

/// One test, by its identity (`docs/run.md`, "Reports").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TestCase {
    /// The `name` of every enclosing `<testsuite>`, outermost first.
    pub suites: Vec<String>,
    /// The `classname` of the `<testcase>`.
    pub classname: String,
    /// The `name` of the `<testcase>`.
    pub name: String,
    /// 0, or the rank of this case among the cases of one attempt with the same identity.
    pub occurrence: u32,
    /// The final outcome: that of the last attempt whose reports hold it, `flaky` when an
    /// earlier result of it failed and the last one passed.
    pub outcome: TestOutcome,
    /// Its outcome in each attempt whose reports hold it.
    pub attempts: Vec<TestAttempt>,
    /// The `message` of its last failure, cut to 1024 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The test totals of a task, by final outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TestTotals {
    pub tests: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub flaky: usize,
}

impl TestTotals {
    /// The totals of `cases`.
    #[must_use]
    pub fn of(cases: &[TestCase]) -> Self {
        let mut totals = Self {
            tests: cases.len(),
            ..Self::default()
        };
        for case in cases {
            match case.outcome {
                TestOutcome::Passed => totals.passed += 1,
                TestOutcome::Failed => totals.failed += 1,
                TestOutcome::Skipped => totals.skipped += 1,
                TestOutcome::Flaky => totals.flaky += 1,
            }
        }
        totals
    }
}

/// The reports of a task and the tests they name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Tests {
    /// Every file (or glob) of every attempt, in the order they were found.
    pub reports: Vec<ReportFile>,
    /// Every test, in the order it was first seen.
    pub cases: Vec<TestCase>,
    pub totals: TestTotals,
}

/// What the binary knows of one line of the summary, besides the scheduler's report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub id: String,
    pub project: Option<String>,
    pub task: String,
    /// How each attempt ended, in order (attempt 1 first).
    pub ends: Vec<AttemptEnd>,
    pub tests: Option<Tests>,
}

fn state_name(state: State) -> StateName {
    match state {
        State::Ok => StateName::Ok,
        State::Flaky => StateName::Flaky,
        State::Failed => StateName::Failed,
        State::TimedOut => StateName::TimedOut,
        State::Skipped(_) => StateName::Skipped,
        State::Interrupted => StateName::Interrupted,
        State::Stopped => StateName::Stopped,
    }
}

/// How the executor's text of a failed exit reads: `exit <code>`, `signal <n>`, or anything
/// else.
fn end_of(end: &AttemptEnd) -> End {
    match end {
        AttemptEnd::Succeeded => End::Ok,
        AttemptEnd::Failed(text) => {
            let number = |prefix: &str| {
                text.strip_prefix(prefix)
                    .and_then(|rest| rest.parse::<i64>().ok())
            };
            if let Some(code) = number("exit ") {
                End::Exit { code }
            } else if let Some(signal) = number("signal ") {
                End::Signal { signal }
            } else {
                End::Failed {
                    detail: text.clone(),
                }
            }
        }
        AttemptEnd::TimedOut => End::TimedOut,
        AttemptEnd::Stopped => End::Stopped,
        AttemptEnd::NotStarted(reason) => End::NotStarted {
            reason: reason.clone(),
        },
    }
}

/// The document of a run: `seen` has one entry per report of `outcome`, in the same order.
#[must_use]
pub fn document(targets: &[String], seen: &[Seen], outcome: &Outcome) -> RunDocument {
    document_steps(targets, seen, outcome, &[])
}

fn step_result(
    report: &StepReport,
    steps: &[StepReport],
    id: &dyn Fn(usize) -> String,
) -> StepResult {
    let (state, flaky, reason, by) = match report.state {
        StepState::Success => (StepStateName::Success, report.flaky, None, None),
        StepState::Failure => (StepStateName::Failure, false, None, None),
        StepState::TimedOut => (StepStateName::TimedOut, false, None, None),
        StepState::Cancelled => (StepStateName::Cancelled, false, None, None),
        StepState::Skipped(StepSkip::Blocked(Blocker::Step(step))) => (
            StepStateName::Skipped,
            false,
            Some(StepReason::Blocked),
            Some((
                steps.get(step).map_or_else(String::new, |s| s.id.clone()),
                ByKind::Step,
            )),
        ),
        StepState::Skipped(StepSkip::Blocked(Blocker::Task(task))) => (
            StepStateName::Skipped,
            false,
            Some(StepReason::Blocked),
            Some((id(task), ByKind::Task)),
        ),
        StepState::Skipped(StepSkip::AfterFailure) => (
            StepStateName::Skipped,
            false,
            Some(StepReason::AfterFailure),
            None,
        ),
        StepState::Skipped(StepSkip::NotAffected) => (
            StepStateName::Skipped,
            false,
            Some(StepReason::NotAffected),
            None,
        ),
        StepState::Skipped(StepSkip::When) => {
            (StepStateName::Skipped, false, Some(StepReason::When), None)
        }
        StepState::Skipped(StepSkip::Platform) => (
            StepStateName::Skipped,
            false,
            Some(StepReason::Platform),
            None,
        ),
    };
    StepResult {
        workflow: report.workflow.clone(),
        id: report.id.clone(),
        gate: report.gate,
        state,
        conclusion: Some(state),
        title: None,
        posted: None,
        flaky,
        reason,
        by_kind: by.as_ref().map(|(_, kind)| *kind),
        by: by.map(|(name, _)| name),
        tasks: report.tasks.iter().map(|task| id(*task)).collect(),
        duration_ms: report.duration,
    }
}

/// [`document`] of a run with steps (DEC-0057): `steps` has one report per step of the plan.
#[must_use]
pub fn document_steps(
    targets: &[String],
    seen: &[Seen],
    outcome: &Outcome,
    steps: &[StepReport],
) -> RunDocument {
    let id = |index: usize| seen.get(index).map_or_else(String::new, |s| s.id.clone());
    let mut totals = Totals {
        tasks: outcome.reports.len(),
        ..Totals::default()
    };
    let mut tasks = Vec::with_capacity(outcome.reports.len());
    for (index, report) in outcome.reports.iter().enumerate() {
        match report.state {
            State::Ok | State::Stopped => totals.ok += 1,
            State::Flaky => totals.flaky += 1,
            State::Failed => totals.failed += 1,
            State::TimedOut => totals.timed_out += 1,
            State::Skipped(_) => totals.skipped += 1,
            State::Interrupted => totals.interrupted += 1,
        }
        let skipped = match report.state {
            State::Skipped(Skip::Blocked { by }) => Some(Skipped::Blocked { by: id(by) }),
            State::Skipped(Skip::BlockedByStep { step }) => Some(Skipped::BlockedByStep {
                step: steps.get(step).map_or_else(String::new, |s| s.id.clone()),
            }),
            State::Skipped(Skip::AfterFailure { by }) => Some(Skipped::AfterFailure { by: id(by) }),
            State::Skipped(Skip::AfterInterrupt) => Some(Skipped::AfterInterrupt),
            State::Ok
            | State::Stopped
            | State::Flaky
            | State::Failed
            | State::TimedOut
            | State::Interrupted => None,
        };
        let entry = seen.get(index);
        let ends = entry
            .map(|s| {
                s.ends
                    .iter()
                    .zip(1_u32..)
                    .map(|(end, attempt)| Attempt {
                        attempt,
                        end: end_of(end),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let waited = report.waiting_for.is_some();
        tasks.push(TaskResult {
            id: id(index),
            project: entry.and_then(|s| s.project.clone()),
            task: entry.map_or_else(String::new, |s| s.task.clone()),
            state: state_name(report.state),
            attempts: report.attempts,
            ends,
            skipped,
            duration_ms: report.duration,
            waited_ms: waited.then_some(report.waited),
            waiting_for: report.waiting_for.clone(),
            ready_ms: None,
            tests: entry.and_then(|s| s.tests.clone()),
            cache: None,
            diagnostics: Vec::new(),
        });
    }
    RunDocument {
        schema: RUN_SCHEMA.to_owned(),
        targets: targets.to_vec(),
        exit_code: outcome.exit_code(),
        interrupted: outcome.interrupted,
        totals,
        tasks,
        steps: steps
            .iter()
            .map(|step| step_result(step, steps, &id))
            .collect(),
    }
}

/// The document as the file holds it: pretty JSON and an end of line.
#[must_use]
pub fn to_json(document: &RunDocument) -> String {
    serde_json::to_string_pretty(document).map_or_else(|_| String::new(), |text| text + "\n")
}

/// The JSON Schema of `codebase-run/1`, as `schema/codebase-run-1.json` holds it.
#[must_use]
pub fn run_json_schema() -> String {
    let schema = schemars::schema_for!(RunDocument);
    serde_json::to_string_pretty(&schema).map_or_else(|_| String::new(), |text| text + "\n")
}
