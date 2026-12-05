//! The steps of a run as checks (MIS-0052, DEC-0059): follows the events of the scheduler and
//! keeps, for each step instance, where it is, then what became of it. The model is that of
//! `codebase_report::steps`, which renders it; nothing here prints. The end of a step is the
//! scheduler's own report (`Event::StepFinished`), so that the live lines, the final block, the
//! Markdown, the check runs and the JSON agree.

use codebase_report::steps::{
    Done, End, Ended, Instance, Resolver, Status, TaskEnd, TaskLine, Why, end_line, start_line,
};
use codebase_run::{
    AttemptEnd, Blocker, Event, Millis, Outcome, State, Step as PlanStep, StepReport, StepSkip,
    StepState,
};

/// What is known of a task.
#[derive(Clone, Default)]
struct Record {
    first_start: Option<Millis>,
    last_end: Millis,
    attempts: u32,
    /// How its last failed attempt ended.
    how: String,
    state: Option<State>,
}

/// The progress of the instances of a run.
pub(super) struct Tracker {
    steps: Vec<PlanStep>,
    /// The platform of each instance, for a skip because of it.
    platforms: Vec<String>,
    /// The id of each task, as the summary writes it.
    ids: Vec<String>,
    tasks: Vec<Record>,
    /// The time of the run at which the first task of each instance started.
    started: Vec<Option<Millis>>,
    /// How many tasks of each instance have finished.
    finished_tasks: Vec<usize>,
    ended: Vec<Ended>,
    /// The final state of each instance, once it has ended: made once, when it ends.
    done: Vec<Option<Done>>,
    /// The instances that hold each task, by position of the task (MIS-0065: not a search of
    /// every step at every event).
    owners: Vec<Vec<usize>>,
    /// Where the steps are and the roots of their chains of blocks.
    resolver: Resolver,
    now: Millis,
    /// Whether the model changed since the last call of `take_changed`.
    changed: bool,
    /// Whether the transition lines are wanted (not in live mode).
    lines: bool,
}

impl Tracker {
    pub(super) fn new(
        steps: Vec<PlanStep>,
        platforms: Vec<String>,
        ids: Vec<String>,
        lines: bool,
    ) -> Self {
        let count = steps.len();
        let ended: Vec<Ended> = steps
            .iter()
            .map(|step| Ended {
                workflow: step.workflow.clone(),
                id: step.id.clone(),
                gate: step.gate,
                needs: step.needs.clone(),
                end: End::Cancelled,
                flaky: false,
                duration_ms: None,
                tasks: Vec::new(),
            })
            .collect();
        let mut owners: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
        for (index, step) in steps.iter().enumerate() {
            for task in &step.tasks {
                if let Some(list) = owners.get_mut(*task)
                    && !list.contains(&index)
                {
                    list.push(index);
                }
            }
        }
        let resolver = Resolver::new(&ended);
        Self {
            tasks: vec![Record::default(); ids.len()],
            owners,
            resolver,
            steps,
            platforms,
            ids,
            started: vec![None; count],
            finished_tasks: vec![0; count],
            ended,
            done: vec![None; count],
            now: 0,
            changed: true,
            lines,
        }
    }

    /// The number of instances.
    pub(super) fn len(&self) -> usize {
        self.steps.len()
    }

    /// The time of the run at the last event.
    pub(super) fn now(&self) -> Millis {
        self.now
    }

    /// True once after each change of the model.
    pub(super) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    fn of_task(&self, task: usize) -> Vec<usize> {
        self.owners.get(task).cloned().unwrap_or_default()
    }

    fn line_of(&self, index: usize) -> Option<Instance> {
        self.instance_at(index)
    }

    /// Takes an event in; returns the transition lines to print, when they are wanted.
    pub(super) fn event(&mut self, event: &Event) -> Vec<String> {
        let mut lines = Vec::new();
        match event {
            Event::Started { task, attempt, at } => {
                self.now = self.now.max(*at);
                if let Some(record) = self.tasks.get_mut(*task) {
                    record.first_start.get_or_insert(*at);
                    record.attempts = *attempt;
                }
                let owners = self.of_task(*task);
                for index in owners {
                    if self.started.get(index).is_some_and(Option::is_none) {
                        if let Some(started) = self.started.get_mut(index) {
                            *started = Some(*at);
                        }
                        if self.lines
                            && let Some(instance) = self.line_of(index)
                        {
                            lines.push(start_line(&instance));
                        }
                    }
                }
                self.changed = true;
            }
            Event::Ended { task, end, at, .. } => {
                self.now = self.now.max(*at);
                if let Some(record) = self.tasks.get_mut(*task) {
                    record.last_end = *at;
                    match end {
                        AttemptEnd::Failed(text) => record.how.clone_from(text),
                        AttemptEnd::TimedOut => "timed out".clone_into(&mut record.how),
                        AttemptEnd::NotStarted(_) => {
                            "could not be started".clone_into(&mut record.how);
                        }
                        AttemptEnd::Succeeded | AttemptEnd::Stopped => {}
                    }
                }
            }
            Event::Finished { task, state, at } => {
                self.now = self.now.max(*at);
                if let Some(record) = self.tasks.get_mut(*task) {
                    record.state = Some(*state);
                    if record.first_start.is_none() {
                        record.last_end = 0;
                    }
                }
                let owners = self.of_task(*task);
                for index in owners {
                    if let Some(count) = self.finished_tasks.get_mut(index) {
                        *count = count.saturating_add(1);
                    }
                }
                self.changed = true;
            }
            Event::StepFinished { step, report, at } => {
                self.now = self.now.max(*at);
                self.finish_step(*step, report);
                if self.lines
                    && let Some(instance) = self.line_of(*step)
                {
                    lines.push(end_line(&instance));
                }
                self.changed = true;
            }
            Event::Retry { .. }
            | Event::Terminate { .. }
            | Event::Kill { .. }
            | Event::Ready { .. }
            | Event::Interrupt { .. } => {}
        }
        lines
    }

    fn task_line(&self, task: usize) -> TaskLine {
        let record = self.tasks.get(task).cloned().unwrap_or_default();
        let state = match record.state {
            Some(State::Ok | State::Stopped) | None => TaskEnd::Ok,
            Some(State::Flaky) => TaskEnd::Flaky,
            Some(State::Failed) => TaskEnd::Failed,
            Some(State::TimedOut) => TaskEnd::TimedOut,
            Some(State::Skipped(_)) => TaskEnd::Skipped,
            Some(State::Interrupted) => TaskEnd::Interrupted,
        };
        let duration_ms = record
            .first_start
            .map_or(0, |first| record.last_end.saturating_sub(first));
        TaskLine {
            id: self.ids.get(task).cloned().unwrap_or_default(),
            state,
            attempts: record.attempts,
            duration_ms,
            how: if matches!(state, TaskEnd::Failed | TaskEnd::TimedOut) {
                record.how
            } else {
                String::new()
            },
        }
    }

    fn finish_step(&mut self, index: usize, report: &StepReport) {
        let end = end_of(
            report.state,
            || self.platforms.get(index).cloned().unwrap_or_default(),
            |by| {
                self.steps
                    .get(by)
                    .map(|step| step.id.clone())
                    .unwrap_or_default()
            },
            &self.ids,
        );
        let tasks: Vec<TaskLine> = report
            .tasks
            .iter()
            .map(|task| self.task_line(*task))
            .collect();
        if let Some(slot) = self.ended.get_mut(index) {
            slot.end = end;
            slot.flaky = report.flaky;
            slot.duration_ms = report.duration;
            slot.tasks = tasks;
        }
        let done = self.resolver.done(index, &self.ended);
        if let Some(slot) = self.done.get_mut(index) {
            *slot = Some(done);
        }
    }

    /// The instance at `index` now: where it is.
    fn instance_at(&self, index: usize) -> Option<Instance> {
        let step = self.steps.get(index)?;
        let status = if let Some(Some(done)) = self.done.get(index) {
            Status::Done(done.clone())
        } else if let Some(Some(since)) = self.started.get(index) {
            Status::InProgress {
                done: self.finished_tasks.get(index).copied().unwrap_or(0),
                total: step.tasks.len(),
                since_ms: *since,
            }
        } else {
            let waiting: Vec<String> = step
                .needs
                .iter()
                .filter(|need| !self.done.get(**need).is_none_or(Option::is_some))
                .filter_map(|need| self.steps.get(*need).map(|s| s.id.clone()))
                .collect();
            if waiting.is_empty() {
                Status::Queued
            } else {
                Status::Waiting(waiting)
            }
        };
        Some(Instance {
            workflow: step.workflow.clone(),
            id: step.id.clone(),
            status,
            tasks: self
                .ended
                .get(index)
                .map_or_else(Vec::new, |e| e.tasks.clone()),
        })
    }

    /// The instances now: each where it is.
    pub(super) fn instances(&self) -> Vec<Instance> {
        (0..self.steps.len())
            .filter_map(|index| self.instance_at(index))
            .collect()
    }
}

/// How a step ended, in the words of the model: `platform` gives the platform of the instance,
/// `step` the id of the step at a position.
fn end_of(
    state: StepState,
    platform: impl FnOnce() -> String,
    step: impl FnOnce(usize) -> String,
    ids: &[String],
) -> End {
    match state {
        StepState::Success => End::Success,
        StepState::Failure => End::Failure,
        StepState::TimedOut => End::TimedOut,
        StepState::Cancelled => End::Cancelled,
        StepState::Skipped(skip) => End::Skipped(match skip {
            StepSkip::When => Why::When,
            StepSkip::NotAffected => Why::NotAffected,
            StepSkip::Platform => Why::Platform(platform()),
            StepSkip::AfterFailure => Why::AfterFailure,
            StepSkip::Blocked(Blocker::Step(by)) => Why::Blocked(step(by)),
            StepSkip::Blocked(Blocker::Task(by)) => {
                Why::Blocked(ids.get(by).cloned().unwrap_or_default())
            }
        }),
    }
}

/// The line of a task in a check, from its report in the outcome of the run.
fn line_of_report(task: usize, outcome: &Outcome, ids: &[String]) -> TaskLine {
    let report = outcome.reports.get(task);
    let state = match report.map(|r| r.state) {
        Some(State::Ok | State::Stopped) | None => TaskEnd::Ok,
        Some(State::Flaky) => TaskEnd::Flaky,
        Some(State::Failed) => TaskEnd::Failed,
        Some(State::TimedOut) => TaskEnd::TimedOut,
        Some(State::Skipped(_)) => TaskEnd::Skipped,
        Some(State::Interrupted) => TaskEnd::Interrupted,
    };
    let how = match report.and_then(|r| r.failure.as_ref()) {
        Some(AttemptEnd::Failed(text)) => text.clone(),
        Some(AttemptEnd::TimedOut) => "timed out".to_owned(),
        Some(AttemptEnd::NotStarted(_)) => "could not be started".to_owned(),
        Some(AttemptEnd::Succeeded | AttemptEnd::Stopped) | None => String::new(),
    };
    TaskLine {
        id: ids.get(task).cloned().unwrap_or_default(),
        state,
        attempts: report.map_or(0, |r| r.attempts),
        duration_ms: report.map_or(0, |r| r.duration),
        how: if matches!(state, TaskEnd::Failed | TaskEnd::TimedOut) {
            how
        } else {
            String::new()
        },
    }
}

/// The instances of the steps of the workflows of strings (MIS-0060), once the run has ended:
/// each step as the scheduler reported it, its tasks as the outcome has them. They have no
/// `needs`, no `matrix` and no `when`, and are never in the live block, the final block or the
/// run JSON: only `--report-md` and `--checks github` report them.
pub(super) fn string_instances(
    reports: &[StepReport],
    outcome: &Outcome,
    ids: &[String],
) -> Vec<Instance> {
    let ended: Vec<Ended> = reports
        .iter()
        .map(|report| Ended {
            workflow: report.workflow.clone(),
            id: report.id.clone(),
            gate: report.gate,
            needs: Vec::new(),
            end: end_of(report.state, String::new, |_| String::new(), ids),
            flaky: report.flaky,
            duration_ms: report.duration,
            tasks: report
                .tasks
                .iter()
                .map(|task| line_of_report(*task, outcome, ids))
                .collect(),
        })
        .collect();
    codebase_report::steps::instances(&ended)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use codebase_run::Skip;

    use super::*;

    /// MIS-0065 K3 (NB-0102 N5): 4000 steps in a chain, the first one failing, take their events
    /// in well under a second in release and under two in debug. Before, each event looked at
    /// every step and rebuilt every instance: 15.8 s.
    #[test]
    fn the_tracker_takes_4000_chained_steps_in_under_two_seconds() {
        let count = 4_000;
        let steps: Vec<PlanStep> = (0..count)
            .map(|n| PlanStep {
                workflow: "w".to_owned(),
                id: format!("s{n}"),
                gate: false,
                tasks: vec![n],
                needs: if n == 0 { vec![] } else { vec![n - 1] },
                skip: None,
            })
            .collect();
        let ids: Vec<String> = (0..count).map(|n| format!("p#t{n}")).collect();
        let mut tracker = Tracker::new(steps, vec![String::new(); count], ids, true);
        let started = Instant::now();
        let mut lines = 0;
        let mut at = 0;
        let mut step = |tracker: &mut Tracker, n: usize, state: State, step: StepState| {
            at += 1;
            let events = [
                Event::Finished { task: n, state, at },
                Event::StepFinished {
                    step: n,
                    report: StepReport {
                        workflow: "w".to_owned(),
                        id: format!("s{n}"),
                        gate: false,
                        tasks: vec![n],
                        state: step,
                        flaky: false,
                        duration: None,
                    },
                    at,
                },
            ];
            let mut lines = 0;
            for event in &events {
                lines += tracker.event(event).len();
            }
            lines
        };
        // The first step fails: its task starts, ends and finishes.
        for event in [
            Event::Started {
                task: 0,
                attempt: 1,
                at: 0,
            },
            Event::Ended {
                task: 0,
                attempt: 1,
                end: AttemptEnd::Failed("exit 1".to_owned()),
                at: 1,
            },
        ] {
            lines += tracker.event(&event).len();
        }
        lines += step(&mut tracker, 0, State::Failed, StepState::Failure);
        for n in 1..count {
            lines += step(
                &mut tracker,
                n,
                State::Skipped(Skip::BlockedByStep { step: n - 1 }),
                StepState::Skipped(StepSkip::Blocked(Blocker::Step(n - 1))),
            );
        }
        let model = tracker.instances();
        let took = started.elapsed();
        assert_eq!(model.len(), count);
        assert!(lines >= count, "{lines} transition lines");
        let last = codebase_report::steps::phrase(&model[count - 1], 0);
        assert_eq!(
            last,
            format!("skipped: blocked by s{} (s0 failure)", count - 2)
        );
        assert!(took < Duration::from_secs(2), "{took:?}");
    }
}
