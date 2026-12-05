//! The scheduler of `codebase run` (design/06 sections 3 and 11, MIS-0026): which task starts
//! when, how many at a time, what a failure, a retry, a timeout or a Ctrl-C does. It is a state
//! machine over the tasks of a plan, driven through an [`Executor`]: it starts no process, has
//! no clock of its own (the executor tells the time) and no thread, so that every decision is
//! tested with a fake executor, deterministically.
//!
//! The pure parts of running a task live here too: the shell-less parser of `run`
//! ([`parse_run`]), environment files ([`parse_env_file`]), durations, the escaping of a
//! task's output and the summary; and the run as a JSON document, `codebase-run/1`
//! ([`document`], MIS-0041).

pub mod codes;
mod command;
pub mod document;
mod schedule;
mod text;
mod types;

pub use command::{CommandError, Segment, parse_run};
pub use schedule::{run, run_steps};
pub use text::{
    duration_text, escape_output, parse_duration, parse_env_file, summary, summary_steps,
};
pub use types::{
    Admission, AttemptEnd, Blocker, Event, Executor, Exit, Kind, Millis, OnFailure, Options,
    Outcome, PlanError, Readiness, ReadyAnswer, Report, Skip, State, Step, StepOutcome, StepReport, StepSkip, StepState, Stop, Task,
    Wake,
};
