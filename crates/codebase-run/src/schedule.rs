//! The scheduler: a loop over the executor. Stub of the tests commit.

use crate::types::{Executor, Options, Outcome, PlanError, Task};

/// Runs `tasks`, in the order of the plan, through `executor`.
///
/// # Errors
///
/// A task that needs a task that does not come before it in the plan.
pub fn run<E: Executor>(
    _tasks: &[Task],
    _options: &Options,
    _executor: &mut E,
) -> Result<Outcome, PlanError> {
    Ok(Outcome {
        reports: Vec::new(),
        interrupted: false,
        events: Vec::new(),
    })
}
