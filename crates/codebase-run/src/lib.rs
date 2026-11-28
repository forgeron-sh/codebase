//! The scheduler of `codebase run` (design/06 sections 3 and 11, MIS-0026): which task starts
//! when, how many at a time, what a failure, a retry, a timeout or a Ctrl-C does. It is a state
//! machine over the tasks of a plan, driven through an [`Executor`]: it starts no process, has
//! no clock of its own (the executor tells the time) and no thread, so that every decision is
//! tested with a fake executor, deterministically.

pub mod codes;
mod schedule;
mod text;
mod types;

pub use schedule::run;
pub use text::parse_duration;
pub use types::{
    AttemptEnd, Event, Executor, Exit, Millis, OnFailure, Options, Outcome, PlanError, Report,
    Skip, State, Stop, Task, Wake,
};
