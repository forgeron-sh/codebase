//! The texts of a run: durations, environment files, the escaping of a task's output and the
//! summary.

use crate::types::{
    AttemptEnd, Blocker, Millis, Outcome, Skip, State, StepReport, StepSkip, StepState,
};

/// A duration as the contract writes it, digits and a unit (`500ms`, `30s`, `5m`, `1h`), in
/// milliseconds; `None` for anything else or a value too large.
#[must_use]
pub fn parse_duration(text: &str) -> Option<Millis> {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let (number, unit) = (text.get(..digits)?, text.get(digits..)?);
    if number.is_empty() {
        return None;
    }
    let value: Millis = number.parse().ok()?;
    let factor: Millis = match unit {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    value.checked_mul(factor)
}

/// A duration rounded to 100 ms, `1.2s`: the one field of the summary that changes from run
/// to run.
#[must_use]
pub fn duration_text(duration: Millis) -> String {
    let tenths = duration.saturating_add(50) / 100;
    format!("{}.{}s", tenths / 10, tenths % 10)
}

/// The variables of an environment file: `KEY=VALUE` per line, `KEY` a name of letters, digits
/// and `_` not starting with a digit, `VALUE` everything after the first `=`, as it is written
/// (no quoting rules, no expansion). Empty lines and lines starting with `#` are skipped; a
/// line ending CRLF loses its CR.
///
/// # Errors
///
/// The first line (1-based) that is not that, with what is wrong.
pub fn parse_env_file(text: &str) -> Result<Vec<(String, String)>, (usize, String)> {
    let mut out = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains('\0') {
            return Err((
                index + 1,
                "the line holds a NUL character, which no environment can hold".to_owned(),
            ));
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err((index + 1, "the line has no `=`".to_owned()));
        };
        let valid = key
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err((
                index + 1,
                "the name before `=` is not letters, digits and `_` (not starting with a digit)"
                    .to_owned(),
            ));
        }
        out.push((key.to_owned(), value.to_owned()));
    }
    Ok(out)
}

/// A line of a task's output for the terminal: every control character but the tab written
/// `\u{..}`, so that an escape sequence of a task cannot drive the terminal.
#[must_use]
pub fn escape_output(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if c.is_control() && c != '\t' {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

fn attempts(count: u32) -> String {
    if count == 1 {
        "1 attempt".to_owned()
    } else {
        format!("{count} attempts")
    }
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Ok => "ok",
        State::Flaky => "flaky",
        State::Failed => "failed",
        State::TimedOut => "timed out",
        State::Skipped(_) => "skipped",
        State::Interrupted => "interrupted",
        State::Stopped => "stopped",
    }
}

/// The summary of a run: one line per task, in the order of the plan, then the totals.
///
/// ```text
/// ok          packages/a#build  1 attempt  0.3s
/// flaky       packages/a#test  2 attempts, attempt 1: exit 1  0.6s
/// failed      packages/b#build  1 attempt: exit 2  0.1s
/// skipped     packages/b#test  needs packages/b#build, which failed  0.0s
/// 4 tasks: 1 ok, 1 flaky, 1 failed, 0 timed out, 1 skipped, 0 interrupted
/// ```
///
/// The duration ends every task line and is its only field that changes from run to run.
/// `ids` are the ids of the tasks, as they are printed (escaped).
#[must_use]
pub fn summary(ids: &[String], outcome: &Outcome) -> String {
    summary_steps(ids, &[], outcome)
}

/// How a step that blocked a task is said to have ended, in `needs step fmt, which failed`.
fn step_how(state: StepState) -> &'static str {
    match state {
        StepState::Success => "succeeded",
        StepState::Failure => "failed",
        StepState::TimedOut => "timed out",
        StepState::Cancelled => "was cancelled",
        StepState::Skipped(_) => "was skipped",
    }
}

/// The step at the root of the blocks behind the step at `start`: the first one on the chain that
/// is not itself skipped because of another step. It is `start` when nothing is behind it.
fn root_step(steps: &[StepReport], start: usize) -> usize {
    let mut current = start;
    // A step needs earlier steps only, so the chain is shorter than the steps; the bound keeps
    // a malformed plan from looping.
    for _ in 0..steps.len() {
        match steps.get(current).map(|step| step.state) {
            Some(StepState::Skipped(StepSkip::Blocked(Blocker::Step(next)))) => current = next,
            _ => break,
        }
    }
    current
}

/// [`summary`] of a run with steps (DEC-0057): the same lines, and a task that never started
/// because a step it waits for does not count as passed says so (`needs step fmt, which
/// failed`), the one change of the text. The steps get no line of their own here.
#[must_use]
pub fn summary_steps(ids: &[String], steps: &[StepReport], outcome: &Outcome) -> String {
    let id = |index: usize| ids.get(index).map_or("?", String::as_str);
    let mut out = String::new();
    let mut counts = [0_usize; 6];
    for (index, report) in outcome.reports.iter().enumerate() {
        let slot = match report.state {
            State::Ok | State::Stopped => 0,
            State::Flaky => 1,
            State::Failed => 2,
            State::TimedOut => 3,
            State::Skipped(_) => 4,
            State::Interrupted => 5,
        };
        if let Some(count) = counts.get_mut(slot) {
            *count += 1;
        }
        let cause = match &report.failure {
            Some(AttemptEnd::Failed(text)) => text.clone(),
            Some(AttemptEnd::NotStarted(_)) => "could not be started".to_owned(),
            Some(AttemptEnd::TimedOut) => "timed out".to_owned(),
            Some(AttemptEnd::Succeeded | AttemptEnd::Stopped) | None => String::new(),
        };
        // A task skipped while it waited for a slot of its class says so.
        let waiting = report
            .waiting_for
            .as_ref()
            .map_or_else(String::new, |class| {
                format!(" while waiting for slot {class}")
            });
        let detail = match report.state {
            // No attempt and ok: the result was restored from the cache, not run.
            State::Ok if report.attempts == 0 => "cached".to_owned(),
            State::Ok | State::Stopped | State::TimedOut | State::Interrupted => {
                attempts(report.attempts)
            }
            State::Flaky => {
                format!(
                    "{}, attempt {}: {cause}",
                    attempts(report.attempts),
                    report.attempts.saturating_sub(1)
                )
            }
            State::Failed => format!("{}: {cause}", attempts(report.attempts)),
            State::Skipped(Skip::Blocked { by }) => {
                let how = outcome
                    .reports
                    .get(by)
                    .map_or("failed", |r| state_name(r.state));
                format!("needs {}, which {how}", id(by))
            }
            State::Skipped(Skip::BlockedByStep { step }) => {
                // A step skipped because of another one is not the cause: the failure behind it is.
                let (name, how) = steps
                    .get(root_step(steps, step))
                    .map_or(("?".to_owned(), "failed"), |s| {
                        (escape_output(&s.id), step_how(s.state))
                    });
                format!("needs step {name}, which {how}")
            }
            State::Skipped(Skip::AfterFailure { by }) => {
                format!("not started: {} failed{waiting}", id(by))
            }
            State::Skipped(Skip::AfterInterrupt) => format!("not started: interrupted{waiting}"),
        };
        // A task that waited for a slot of its class and then ran says how long it waited.
        let detail = match (&report.waiting_for, report.state) {
            (
                Some(class),
                State::Ok
                | State::Stopped
                | State::Flaky
                | State::Failed
                | State::TimedOut
                | State::Interrupted,
            ) => {
                format!(
                    "{detail}, waited {} for slot {class}",
                    duration_text(report.waited)
                )
            }
            (Some(_) | None, _) => detail,
        };
        out.push_str(&format!(
            "{:<11} {}  {detail}  {}\n",
            state_name(report.state),
            id(index),
            duration_text(report.duration)
        ));
    }
    let [ok, flaky, failed, timed_out, skipped, interrupted] = counts;
    let total = outcome.reports.len();
    let noun = if total == 1 { "task" } else { "tasks" };
    out.push_str(&format!(
        "{total} {noun}: {ok} ok, {flaky} flaky, {failed} failed, {timed_out} timed out, {skipped} skipped, {interrupted} interrupted\n"
    ));
    if outcome.interrupted {
        out.push_str("interrupted: Ctrl-C stopped the run\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, state: StepState) -> StepReport {
        StepReport {
            workflow: "w".to_owned(),
            id: id.to_owned(),
            gate: false,
            tasks: Vec::new(),
            state,
            flaky: false,
            duration: None,
        }
    }

    #[test]
    fn a_step_blocked_through_skipped_steps_names_the_failure_behind_it() {
        let blocked = |by: usize| StepState::Skipped(StepSkip::Blocked(Blocker::Step(by)));
        let steps = [
            step("fmt", StepState::Failure),
            step("lint", blocked(0)),
            step("test", blocked(1)),
            step(
                "task-blocked",
                StepState::Skipped(StepSkip::Blocked(Blocker::Task(0))),
            ),
        ];
        assert_eq!(root_step(&steps, 2), 0);
        assert_eq!(root_step(&steps, 1), 0);
        assert_eq!(root_step(&steps, 0), 0);
        // A step skipped for another reason is its own root.
        assert_eq!(root_step(&steps, 3), 3);
        // A malformed chain that loops ends.
        let looped = [step("a", blocked(1)), step("b", blocked(0))];
        assert!(root_step(&looped, 0) < 2);
    }

    #[test]
    fn durations_are_digits_and_a_unit() {
        assert_eq!(parse_duration("500ms"), Some(500));
        assert_eq!(parse_duration("10s"), Some(10_000));
        assert_eq!(parse_duration("5m"), Some(300_000));
        assert_eq!(parse_duration("1h"), Some(3_600_000));
        for bad in [
            "",
            "s",
            "10",
            "1.5s",
            "-1s",
            "10 s",
            "1d",
            "99999999999999999999h",
        ] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
    }

    #[test]
    fn durations_are_rounded_to_100_ms() {
        assert_eq!(duration_text(0), "0.0s");
        assert_eq!(duration_text(49), "0.0s");
        assert_eq!(duration_text(50), "0.1s");
        assert_eq!(duration_text(1_234), "1.2s");
        assert_eq!(duration_text(61_960), "62.0s");
    }

    #[test]
    fn env_files_are_key_value_lines() {
        let text = "# comment\nA=1\n\nB= two words \r\nC=x=y\nD=\"q\"\n_E=$HOME\n";
        assert_eq!(
            parse_env_file(text),
            Ok(vec![
                ("A".into(), "1".into()),
                ("B".into(), " two words ".into()),
                ("C".into(), "x=y".into()),
                ("D".into(), "\"q\"".into()),
                ("_E".into(), "$HOME".into()),
            ])
        );
        assert_eq!(parse_env_file("A=1\nnot a line\n").map_err(|e| e.0), Err(2));
        assert_eq!(parse_env_file("export A=1\n").map_err(|e| e.0), Err(1));
        assert_eq!(parse_env_file(" A=1\n").map_err(|e| e.0), Err(1));
        assert_eq!(parse_env_file("1A=1\n").map_err(|e| e.0), Err(1));
        // A NUL cannot be in the environment of a process.
        assert_eq!(parse_env_file("A=1\nB=x\0y\n").map_err(|e| e.0), Err(2));
    }

    #[test]
    fn control_characters_but_the_tab_are_escaped() {
        assert_eq!(
            escape_output("a\u{1b}[31mred\u{7}\rb\tc"),
            "a\\u{1b}[31mred\\u{7}\\u{d}b\tc"
        );
    }
}
