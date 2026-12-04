+++
id = "DEC-0059"
title = "A workflow run is reported as checks: one line per step instance, live in the terminal, final in the summary, as Markdown for the GitHub step summary, in the run JSON, and optionally as one check run per step"
kind = "product"
status = "accepted"
supersedes = []
affects = ["INI-0012", "MIS-0052", "MIS-0053", "MIS-0055", "design/06", "design/08"]
+++

## Context

`codebase run` prints each task's lines with a prefix and ends with one summary line per task (`docs/run.md`). `design/06` §16 asks for a terminal view with one line per running task and symbols that do not rely on colour. The owner wants a workflow run to look like the checks of a GitHub pull request: one line per step with its status, live while it runs and final at the end, the same definition run by `codebase run check` locally and in CI, and a result that `check.yml` can publish as it is. `codebase check --annotate github` already posts a check run through the Checks API (`codebase-github`, MIS-0040), with a token rule, a fallback and limits from `research/github-reporting-limits.md`.

## Options

a. Keep the per-task summary only.
b. A per-step report, from one model: a live view in the terminal, a final block after the task summary, Markdown for `$GITHUB_STEP_SUMMARY`, a `steps` array in the run JSON, and, behind a flag, one GitHub check run per step through the Checks API.
c. Post check runs only, with nothing new locally.

## Choice

Option b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **One model.** The report is a pure function of the run's outcome: for each step instance (DEC-0057, DEC-0058) in the order of the workflow (steps in the order of the merged list, instances in value order), its state, its tasks with their states, its duration (from the start of its first task to the end of its last; none for a gate or a skipped step) and its reason when skipped. It lives in `codebase-report`, with no I/O; the binary prints and posts it. Without a workflow among the targets, nothing of it is printed and every existing output stays byte-identical.
2. **States and words.** While running: `queued`, `waiting` (on needed steps, named), `in progress` (with how many of its tasks have ended). At the end, the conclusions of DEC-0057, which are GitHub's check-run conclusions: `success`, `failure`, `timed_out`, `cancelled`, `skipped`. A step that succeeded with a flaky task says `success (flaky)`, and a step whose tasks were all restored from the cache (INI-0004) says `success (cached)`.
3. **The line.** `<mark> <workflow> / <instance>  <phrase>`, where the phrase is `successful in 4.2s`, `failing after 31.0s: crates/x#clippy exit 101`, `timed out after 5m0.0s: <task>`, `cancelled after 2.0s`, `skipped: when is false`, `skipped: not affected`, `skipped: platform darwin-arm64`, `skipped: blocked by fmt`, `skipped: after a failure`, `waiting for fmt, clippy`, `in progress: 3 of 12 tasks, 12s`. The mark is `✓`, `✗`, `-`, `!`, `*` or `.`; the words carry the state on their own (`design/06` §16, `design/10` §11), so colour and marks may be dropped without losing anything. Durations are written as the run's summary writes them and are the only part that changes between two runs.
4. **Live.** When standard output is a terminal on Unix, `TERM` is not `dumb` and `--plain` is not given, the block of step lines is drawn under the task output and redrawn in place (cursor up and erase line, the two ANSI sequences, no new dependency), at most 10 times a second. Anywhere else (a pipe, CI, Windows, `--plain`), a line is printed on standard error when a step starts and when it ends, never redrawn. The task lines and Codebase's own lines are unchanged.
5. **Final.** After the per-task summary and its totals, the final block: one line per instance, then `<n> checks: <a> successful, <b> failing, <c> skipped, <d> cancelled`. The exit code does not change (DEC-0057).
6. **Markdown.** `--report-md <file>` appends the final block as Markdown (a heading with the workflow, a table: mark, step, conclusion, duration, detail) to `<file>`, so that `--report-md "$GITHUB_STEP_SUMMARY"` publishes it on the run's page as it is. Text that comes from the contract or a task id is escaped for Markdown and HTML. The size GitHub accepts for a step summary is recorded with its source in `research/github-reporting-limits.md` before it is used; past it, the table is cut and a last row says how many lines were left out. A file that cannot be written is a warning that changes no exit code.
7. **JSON.** `codebase-run/1` gains an optional `steps` array (instance id, workflow, step id, matrix values, state, reason, tasks, duration), absent without a workflow target.
8. **Check runs.** `--checks github` posts, once the run has ended, one completed check run per step instance, named `<workflow> / <instance>`, with its conclusion, a title (the phrase of 3) and a summary listing its tasks and their states. **Never a line of a task's output**: a task may print a secret, and a check run is readable by everyone who can read the repository. It uses the client, the token rules, the retry rules and the API version of `codebase-github` as `codebase check --annotate github` does (`docs/ci.md`). At most 50 check runs per run: past that, one check run named `<workflow>` carries the whole table. When posting fails or cannot start (no token, a pull request from a fork, a refusal), one `codebase:` warning line with its code says so, the Markdown of 6 still goes to its file when one is given, and the exit code does not change.
9. **The same definition locally and in CI.** `codebase run check` is the command in both; CI adds `--report-md "$GITHUB_STEP_SUMMARY"` and, where the token may write checks, `--checks github`. Strict environment, `--continue`, `--fail-fast`, `--affected`, `--json`, `--observe` and `--annotate github` keep their meaning with the report.

## Consequences

- `codebase-report` gains a module for steps; `codebase-github` gains the request that creates a completed check run (it can already create and update one).
- The generated `check.yml` of the `base` layer and Codebase's own CI use these flags (MIS-0053).
- What is posted is the step's verdict and its task lines, never logs; the full logs stay in the job's log.

## Revisit

When users ask for task logs in the check run (it would need a redaction the token rules of `docs/ci.md` do not give), for check runs created live at the start of each step, or for a second forge (DEC-0036).
