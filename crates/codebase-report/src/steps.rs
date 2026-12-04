//! A workflow run as checks (DEC-0059, MIS-0052): one line per step instance, from one model.
//! Pure: no I/O, no clock. The binary gives the outcome of the run and the time; every
//! rendering (the final block, the live frame, the transition lines, the Markdown, the bodies
//! of the check runs) is a function of the model.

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

/// The `Done` of the instance at `index` of `steps`, which has ended.
#[must_use]
pub fn done_of(index: usize, steps: &[Ended]) -> Done {
    let _ = (index, steps);
    Done {
        end: End::Cancelled,
        flaky: false,
        gate: false,
        duration_ms: None,
        culprit: None,
    }
}

/// The model of a finished run: one instance per step, in the order given.
#[must_use]
pub fn instances(steps: &[Ended]) -> Vec<Instance> {
    let _ = steps;
    Vec::new()
}

/// The GitHub conclusion word of an end.
#[must_use]
pub fn word(end: &End) -> &'static str {
    let _ = end;
    ""
}

/// The mark of a status: `✓ ✗ - ! * .`.
#[must_use]
pub fn mark(status: &Status) -> char {
    let _ = status;
    '?'
}

/// The phrase of an instance, at time `now_ms` of the run (only an instance in progress reads
/// it).
#[must_use]
pub fn phrase(instance: &Instance, now_ms: u64) -> String {
    let _ = (instance, now_ms);
    String::new()
}

/// `<mark> <workflow> / <instance>  <phrase>`, control characters escaped.
#[must_use]
pub fn line(instance: &Instance, now_ms: u64) -> String {
    let _ = (instance, now_ms);
    String::new()
}

/// The totals line: `<n> checks: <a> successful, <b> failing, <c> skipped, <d> cancelled`.
#[must_use]
pub fn totals(instances: &[Instance]) -> String {
    let _ = instances;
    String::new()
}

/// The final block: one line per instance, then the totals line, each ended by a newline.
#[must_use]
pub fn final_block(instances: &[Instance]) -> String {
    let _ = instances;
    String::new()
}

/// The line printed on standard error when an instance starts.
#[must_use]
pub fn start_line(instance: &Instance) -> String {
    let _ = instance;
    String::new()
}

/// The line printed on standard error when an instance ends.
#[must_use]
pub fn end_line(instance: &Instance) -> String {
    let _ = instance;
    String::new()
}

/// The lines of the live block, each cut to `width - 1` characters, without a newline.
#[must_use]
pub fn frame(instances: &[Instance], now_ms: u64, width: usize, colour: bool) -> Vec<String> {
    let _ = (instances, now_ms, width, colour);
    Vec::new()
}

/// The Markdown of the final block, at most `max_bytes` bytes.
#[must_use]
pub fn markdown(instances: &[Instance], max_bytes: usize) -> String {
    let _ = (instances, max_bytes);
    String::new()
}

/// A check run to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRunBody {
    /// The name of the check run.
    pub name: String,
    /// The JSON body of `POST /repos/{owner}/{repo}/check-runs`.
    pub body: String,
}

/// The most instances that get a check run each.
pub const MAX_CHECK_RUNS: usize = 50;

/// The bodies of the completed check runs of a finished run for commit `head_sha`.
#[must_use]
pub fn check_runs(instances: &[Instance], head_sha: &str) -> Vec<CheckRunBody> {
    let _ = (instances, head_sha);
    Vec::new()
}

/// A duration as the summary of the run writes it: rounded to 100 ms, `1.2s`.
#[must_use]
pub fn duration_text(duration_ms: u64) -> String {
    let _ = duration_ms;
    String::new()
}
