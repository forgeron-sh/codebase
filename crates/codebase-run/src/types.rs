//! The tasks the scheduler is given, the executor it drives, and what it reports.

/// A time, in milliseconds since an origin the executor chooses. The scheduler only compares
/// and adds them.
pub type Millis = u64;

/// A task of the plan, as the scheduler sees it. The plan's order is kept: a task comes after
/// every task it needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    /// The project, for the order of ready tasks.
    pub project: String,
    /// The name of the task, for the order of ready tasks.
    pub name: String,
    /// The positions, in the plan, of the tasks it needs; each comes before it.
    pub needs: Vec<usize>,
    /// `resources.cpus`: the slots it takes (0 is taken as 1; more than `jobs` as `jobs`).
    pub cpus: u32,
    /// `retries`: how many more times a failed task is run.
    pub retries: u32,
    /// `timeout`, per attempt.
    pub timeout: Option<Millis>,
    /// What lasts: an ordinary task ends by itself, a service runs until it is stopped.
    pub kind: Kind,
    /// It runs alone: it starts only when nothing else runs, and nothing starts while it runs.
    pub exclusive: bool,
}

/// How long a task lasts (DEC-0080).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// It ends by itself.
    #[default]
    Ordinary,
    /// It does not end by itself: it is started once, the tasks that need it wait for it to be
    /// ready, and it is stopped when nothing needs it any more. `retries` and `timeout` are not
    /// read for it.
    Service {
        /// The run was asked for it by name: it runs until Ctrl-C, a failure that stops the
        /// run, or its own end, even when nothing needs it.
        held: bool,
        ready: Readiness,
    },
}

/// When a service is ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// As soon as it has started.
    AtStart,
    /// When [`Executor::ready`] says so; stopped, and timed out, if it does not within
    /// `timeout` of its start.
    Probe { timeout: Millis },
}

/// What [`Executor::ready`] answers for a service that has started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadyAnswer {
    /// Not yet.
    Pending,
    Ready,
    /// It cannot become ready: the text says why. The service ends failed.
    Failed(String),
}

/// A step of a workflow as the scheduler sees it (DEC-0057): a node with no process, no slot,
/// no class, no timeout and no attempt. It orders groups of tasks: no task of a step starts
/// before every step it needs has ended and passed, and the step ends when its tasks have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The workflow it belongs to, for the reports.
    pub workflow: String,
    /// The id of the step in its workflow.
    pub id: String,
    /// `targets = []`: it has no task, and its state comes from the steps it needs.
    pub gate: bool,
    /// The tasks its targets select, by position in the plan's tasks. A step with none that is
    /// no gate is not affected (`--affected`): it counts as passed.
    pub tasks: Vec<usize>,
    /// The positions, among the steps, of the steps it needs; each comes before it.
    pub needs: Vec<usize>,
    /// Skipped when the plan was made (`StepSkip::When` or `StepSkip::Platform`, MIS-0051): it
    /// has no task, never waits for the steps it needs, and counts as passed. `None` for every
    /// other step.
    pub skip: Option<StepSkip>,
}

/// What a failure does to the rest of the run (design/06 section 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnFailure {
    /// The default: no new task starts, the running ones finish.
    Stop,
    /// `--continue`: every task that does not depend on a failure still runs.
    Continue,
    /// `--fail-fast`: the running tasks are terminated, as for a timeout.
    FailFast,
}

/// The options of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The slots: `--jobs` (0 is taken as 1).
    pub jobs: u32,
    pub on_failure: OnFailure,
    /// The time between a termination request and the kill (`--kill-grace`).
    pub kill_grace: Millis,
    /// Keep every event in [`Outcome::events`] (the tests). The executor is told each event
    /// either way; a long run (a task retried without end) keeps nothing that grows.
    pub record_events: bool,
}

/// How an attempt's process ended, as the executor saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    Success,
    /// A non-zero exit, a signal: the text says which (`exit 1`, `signal 9`).
    Failure(String),
}

/// Why the scheduler asks a running task to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Its timeout elapsed.
    Timeout,
    /// Another task failed under `--fail-fast`.
    FailFast,
    /// Ctrl-C.
    Interrupt,
    /// A service that nothing needs any more (DEC-0080).
    Done,
}

/// What [`Executor::wait`] returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    /// The time now.
    pub now: Millis,
    /// The Ctrl-C received since the last wait.
    pub interrupts: u32,
}

/// What [`Executor::admit`] answers before an attempt starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// The attempt may start now.
    Granted,
    /// Not yet: every slot of the machine-wide class `class` is held (`holder` says by whom,
    /// for the waiting message). The task waits without its slots of `jobs`, and is asked
    /// again later.
    Waiting { class: String, holder: String },
    /// The attempt cannot start: the text says why, in one line. It has failed as a start
    /// that failed.
    Refused(String),
}

/// What runs the tasks: the processes of the binary, or a fake in the tests.
pub trait Executor {
    /// A running attempt.
    type Handle;

    /// The time now.
    fn now(&mut self) -> Millis;

    /// Asked immediately before attempt `attempt` of the task at `task` starts: whatever the
    /// executor takes for the task (a slot of its class) it takes here, and keeps until it is
    /// told that the task [finished](Event::Finished). Grants every attempt by default.
    fn admit(&mut self, _task: usize, _attempt: u32) -> Admission {
        Admission::Granted
    }

    /// Asked once for each task, as soon as every task it needs has ended and the run may still
    /// start tasks, before it waits for a slot. Returns true when the executor restored the
    /// task's result without a process (a hit of the cache, DEC-0063): the task then ends `ok`
    /// with no attempt, takes no slot of `jobs` and no slot of a class, has no timeout, and
    /// its dependants start after it as after any success. The time the restore took is the
    /// time of [`Executor::now`] before and after the call. Never restores by default.
    fn restore(&mut self, _task: usize) -> bool {
        false
    }

    /// Starts attempt `attempt` (from 1) of the task at `task` in the plan.
    ///
    /// # Errors
    ///
    /// What prevented the start, in one line: the task has then failed this attempt.
    fn start(&mut self, task: usize, attempt: u32) -> Result<Self::Handle, String>;

    /// How the attempt ended, or `None` while it runs. Never blocks.
    fn poll(&mut self, handle: &mut Self::Handle) -> Option<Exit>;

    /// Whether a running service is ready, asked where [`Executor::poll`] is until it says
    /// `Ready` or `Failed`. Never blocks. An executor that knows no service answers `Ready`.
    fn ready(&mut self, _handle: &mut Self::Handle) -> ReadyAnswer {
        ReadyAnswer::Ready
    }

    /// Asks the attempt to stop (Unix: `SIGTERM`, or `SIGINT` for an interrupt, to its group).
    fn terminate(&mut self, handle: &mut Self::Handle, why: Stop);

    /// Stops the attempt unconditionally (Unix: `SIGKILL` to its group).
    fn kill(&mut self, handle: &mut Self::Handle);

    /// Blocks until a running attempt may have ended, a Ctrl-C arrived, or `until` (never when
    /// `None`); returns the time and the Ctrl-C received meanwhile.
    fn wait(&mut self, until: Option<Millis>) -> Wake;

    /// Told every event as it happens, for the lines the binary prints. Does nothing by
    /// default.
    fn event(&mut self, _event: &Event) {}

    /// Told that the task at `task` waits for a slot of `class`, held as `holder` says: when it
    /// starts waiting (`waited` 0), then every 30 s while it still waits, with the time it has
    /// waited. Does nothing by default.
    fn waiting(&mut self, _task: usize, _class: &str, _holder: &str, _waited: Millis) {}
}

/// How one attempt ended, in the scheduler's terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttemptEnd {
    Succeeded,
    /// It exited with a failure: the executor's text.
    Failed(String),
    /// Its timeout elapsed and it was stopped.
    TimedOut,
    /// It was stopped by `--fail-fast` or by Ctrl-C.
    Stopped,
    /// It could not be started: the executor's text.
    NotStarted(String),
}

/// Why a task never started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// It needs, directly or not, the task at `by`, which failed or timed out.
    Blocked { by: usize },
    /// The run stopped starting tasks after the task at `by` failed.
    AfterFailure { by: usize },
    /// A step the task waits for does not count as passed: the step at `step` failed, timed
    /// out, was cancelled or was itself skipped for a reason that does not count as passed.
    BlockedByStep { step: usize },
    /// The run was interrupted before it started.
    AfterInterrupt,
}

/// The final state of a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ok,
    /// It failed, then passed on a retry: the run still succeeds.
    Flaky,
    Failed,
    TimedOut,
    Skipped(Skip),
    /// It was running when Ctrl-C or `--fail-fast` stopped it.
    Interrupted,
    /// A service stopped because nothing needs it any more. It counts as passed.
    Stopped,
}

impl State {
    /// Whether the tasks that need it may start, and a step counts it as success: `Ok`,
    /// `Flaky` and `Stopped`.
    #[must_use]
    pub fn passed(self) -> bool {
        matches!(self, Self::Ok | Self::Flaky | Self::Stopped)
    }
}

/// One step of a run, in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Started {
        task: usize,
        attempt: u32,
        at: Millis,
    },
    Ended {
        task: usize,
        attempt: u32,
        end: AttemptEnd,
        at: Millis,
    },
    /// A failed task is run again: attempt `next` of `of`.
    Retry {
        task: usize,
        next: u32,
        of: u32,
        at: Millis,
    },
    Terminate {
        task: usize,
        why: Stop,
        at: Millis,
    },
    Kill {
        task: usize,
        at: Millis,
    },
    /// The `count`-th Ctrl-C.
    Interrupt {
        count: u32,
        at: Millis,
    },
    Finished {
        task: usize,
        state: State,
        at: Millis,
    },
    /// A service is ready: once, after its `Started`.
    Ready { task: usize, at: Millis },
    /// A step has ended, with the report it will have in the outcome (MIS-0052): after the
    /// `Finished` of each of its tasks, and, for a gate or a step with no task, after the end
    /// of the steps it needs. A step that was skipped when the plan was made ends before the
    /// first task starts. Only a run with steps has these events, once for each step.
    StepFinished {
        step: usize,
        report: StepReport,
        at: Millis,
    },
}

/// What happened to one task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    /// The attempts started (0 for a skipped task).
    pub attempts: u32,
    /// From the start of its first attempt to the end of its last; 0 when it never started.
    pub duration: Millis,
    /// How its last failed attempt ended.
    pub failure: Option<AttemptEnd>,
    /// The time it waited for a slot of a class before it started (or before it was skipped).
    pub waited: Millis,
    /// The class it waited for, if it waited: for a skipped task, the class it was waiting
    /// for when the run stopped.
    pub waiting_for: Option<String>,
}

/// The result of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// One per task, in the order of the plan.
    pub reports: Vec<Report>,
    /// Ctrl-C was received.
    pub interrupted: bool,
    /// Every event, when [`Options::record_events`] asks for them; empty otherwise.
    pub events: Vec<Event>,
}

impl Outcome {
    /// The exit status of `codebase run`: 130 interrupted, 1 a task failed, timed out or was
    /// skipped, 0 every task succeeded (a flaky or a stopped one included).
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        if self.interrupted {
            return 130;
        }
        let all_passed = self
            .reports
            .iter()
            .all(|report| report.state.passed());
        u8::from(!all_passed)
    }
}

/// What a step needs to be blocked by: the first step or task that did not pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// A step it needs that does not count as passed.
    Step(usize),
    /// A task it waits for, outside the step, that failed or timed out.
    Task(usize),
}

/// Why a step was skipped (DEC-0057 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepSkip {
    /// A step it needs does not count as passed, or a task of it did not start because a task
    /// it needs, outside the step, failed.
    Blocked(Blocker),
    /// The run stopped starting tasks after a failure elsewhere.
    AfterFailure,
    /// No task of it is affected (`--affected`). Counts as passed.
    NotAffected,
    /// Its `when` is false for this instance, decided when the plan was made. Counts as passed.
    When,
    /// The instance is for a platform other than the run's. Counts as passed.
    Platform,
}

/// The final state of a step, the first that applies in the order `Cancelled`, `Failure`,
/// `TimedOut`, `Skipped`, `Success` (DEC-0057 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Every task of it ended `ok` or `flaky`, or it is a gate whose needed steps all passed.
    Success,
    /// A task of it failed, or it is a gate one of whose needed steps did not pass.
    Failure,
    /// A task of it timed out and none failed otherwise.
    TimedOut,
    /// The run was interrupted (Ctrl-C, or `--fail-fast` stopped a task of it) before it ended.
    Cancelled,
    Skipped(StepSkip),
}

impl StepState {
    /// Whether a step in this state counts as passed for the steps that need it: it succeeded,
    /// or it was skipped because no task of it is affected, its `when` is false or it is for
    /// another platform.
    #[must_use]
    pub fn passed(self) -> bool {
        matches!(
            self,
            Self::Success
                | Self::Skipped(StepSkip::NotAffected | StepSkip::When | StepSkip::Platform)
        )
    }
}

/// What happened to one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReport {
    pub workflow: String,
    pub id: String,
    pub gate: bool,
    /// The positions of its tasks, in the plan's tasks.
    pub tasks: Vec<usize>,
    pub state: StepState,
    /// Success, and a task of it passed on a retry.
    pub flaky: bool,
    /// From the first start of a task of it to the last end; `None` when no task of it ran
    /// (a gate, a skipped step).
    pub duration: Option<Millis>,
}

/// The result of a run with steps: the tasks' [`Outcome`], and a report for each step, in the
/// order of the steps given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutcome {
    pub outcome: Outcome,
    pub steps: Vec<StepReport>,
}

/// A plan the scheduler cannot run: a `needs` that is not an earlier task, or, with `step`
/// set, a step whose `needs` is not an earlier step or that names a task the plan lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanError {
    pub task: usize,
    pub need: usize,
    /// `task` is the position of a step, and `need` that of what it needs or holds.
    pub step: bool,
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.step {
            write!(
                f,
                "step {} needs or holds {}, which is not an earlier step or a task of the plan",
                self.task, self.need
            )
        } else {
            write!(
                f,
                "task {} needs task {}, which does not come before it in the plan",
                self.task, self.need
            )
        }
    }
}

impl std::error::Error for PlanError {}
