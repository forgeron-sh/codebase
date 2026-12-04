+++
id = "MIS-0052"
title = "Workflow runs as checks: live and final step lines, `--report-md` for the GitHub step summary, `steps` in the run JSON, and `--checks github`"
initiative = "INI-0012"
status = "done"
depends_on = ["MIS-0051"]
decided = ["DEC-0059", "DEC-0057", "DEC-0058", "DEC-0056", "DEC-0053", "DEC-0036", "DEC-0039", "DEC-0033"]
touches = ["research/github-reporting-limits.md", "crates/codebase-report/", "crates/codebase-github/", "crates/codebase-run/", "schema/codebase-run-1.json", "crates/codebase/Cargo.toml", "crates/codebase/src/main.rs", "crates/codebase/src/run/", "crates/codebase/src/annotate.rs", "crates/codebase/src/print.rs", "crates/codebase/tests/", "tests/fixtures/run/", "tests/expect/run/", "tests/expect/ci/", "docs/run.md", "docs/ci.md", "docs/cli.md", "design/11-architecture-and-codebase.md", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs", "examples/", "work/notebook/", "work/runs/MIS-0052/"]
risk = "T2"
needs_owner = []
+++

## Objective

When a target of `codebase run` is a workflow, the run is reported as checks (DEC-0059): one line per step instance with its state, redrawn in place on a Unix terminal while the run goes, printed as transitions elsewhere, and a final block after the task summary; `--report-md <file>` appends the final block as Markdown, for `$GITHUB_STEP_SUMMARY`; `codebase-run/1` carries every step's conclusion; `--checks github` posts one completed check run per step instance through the Checks API, with the token rules and the fallback of `codebase check --annotate github`. The exit code never changes, and a run whose targets name no workflow prints exactly what it prints today.

## Why

INI-0012's third exit criterion, and the owner's words: "a live and final rendering that looks like GitHub pull request checks, one line per step with a status, publishable as is by `check.yml`, the same definition locally and in CI". T2: it sends a token to GitHub, and it writes to the user's terminal while tasks write to it too.

## Constraints

### R1. One model, pure

- In `codebase-report` (no I/O, as its other modules): a function from the run's outcome (steps and instances with their states and reasons from MIS-0050 and MIS-0051, the tasks with their states, durations, cache status when there is one) to the report model of DEC-0059 1, and renderers: the final text block, the live frames, the transition lines, the Markdown, and the bodies of the check runs. Each renderer is a pure function, golden-tested.
- Words and phrases are DEC-0059 3's, with these exact forms: `successful in <d>`, `successful in <d> (flaky)`, `failing after <d>: <task> <how it ended>` (the first failed task in the order of the plan), `timed out after <d>: <task>`, `cancelled after <d>`, `skipped: when is false`, `skipped: not affected`, `skipped: platform <id>`, `skipped: blocked by <step or task>`, `skipped: after a failure`, `waiting for <ids>`, `queued`, `in progress: <n> of <m> tasks, <d>`, and for a gate `successful`, `failing: <step> <conclusion>`; `<d>` as the summary writes durations. The totals line: `<n> checks: <a> successful, <b> failing, <c> skipped, <d> cancelled` (`failing` counts `failure` and `timed_out`). Marks: `✓` success, `✗` failure and timed out, `-` skipped, `!` cancelled, `*` in progress, `.` queued or waiting. `success (cached)` is reserved for INI-0004 and not produced here.
- Every text taken from the contract or the plan (ids, targets, task ids, values) has its control characters written `\u{..}` as the run's output does; Markdown escapes `|`, `` ` ``, `*`, `_`, `<`, `>`, `[`, `]` and `\`.

### R2. Live and final, in the terminal

- **Live mode** when, and only when: standard output is a terminal (`std::io::IsTerminal`), the system is Unix, `TERM` is set and not `dumb`, and `--plain` is not given (a new option of `run`). A debug build also takes it when `CODEBASE_TEST_TERMINAL=1` (for the tests, as `CODEBASE_TEST_LOOPBACK` is used by MIS-0040); a release build does not read that variable.
- In live mode the block of step lines is the last thing on the screen: the writer thread of the run (the only thread that writes, `docs/run.md` "Output") erases it (the ANSI sequences for cursor up and erase line only), writes the queued task lines, and draws it again, at most 10 times a second and once after the last change. The width is `COLUMNS` when it is a positive number, else 80; each line is cut to the width minus one, on a character boundary, so that a redraw never wraps. `NO_COLOR` and `CLICOLOR_FORCE` are honoured for colour; without colour the marks and words stay.
- Elsewhere (a pipe, a file, CI, Windows, `--plain`): one line on standard error when an instance starts (`codebase: <workflow> / <instance>: in progress`) and when it ends (`codebase: <workflow> / <instance>: <phrase>`), never a redraw and no escape sequence.
- In both modes, after the per-task summary and its totals, the final block (one line per instance, then the totals line) is written on standard output. The per-task summary, the task lines, Codebase's own lines, the exit code and `--json` (but its new `steps` fields) are unchanged.

### R3. `--report-md <file>`

- After the run, appends to `<file>` (created when absent) the Markdown of the final block: a heading `### <workflow>` per workflow of the targets, then a table with the columns mark, check, conclusion, duration, detail, one row per instance. Appending is how `$GITHUB_STEP_SUMMARY` is written; nothing else of the file is read or changed.
- The size of a step summary that GitHub accepts is first recorded in `research/github-reporting-limits.md` as a fact with its URL, a quotation and the date read, as the facts F1 to F10 were (MIS-0040). The Markdown written by one run never exceeds it: past it, rows are dropped from the end, and one last row says how many.
- A file that cannot be opened or written is one warning line with its code (R5) and changes neither the output nor the exit code.

### R4. `--checks github`

- After the run, one `POST /repos/{owner}/{repo}/check-runs` per step instance, `status = completed`, with `name` `<workflow> / <instance>`, `head_sha` (the same rule as `check --annotate github`: `pull_request.head.sha` of the event file for a pull request, else `GITHUB_SHA`), `conclusion` the instance's (`success`, `failure`, `timed_out`, `cancelled`, `skipped`), `output.title` the phrase of R1, `output.summary` the instance's tasks, one line each (id, state, attempts, duration), and **no line of any task's output**. More than 50 instances: one check run named `<workflow>`, its summary the Markdown table of R3, and no per-step check run.
- Through `codebase-github` only (the one crate that sends a token, `design/11` §2): its `Token`, its base-URL rule, its headers and API version, its retry and rate-limit rules, no redirect followed. A new request in that crate for a completed check run, with the tests of MIS-0040's kind (a loopback server, the canary token `codebase-canary-token-not-a-secret-7f3a`).
- The fallback: when a check run cannot be posted (an input missing, a refusal `403`/`404`, the API failing after its retry), one warning line on standard error with its code says why and how many were posted, the Markdown of R3 is still written when `--report-md` is given, and the exit code does not change. A token never appears in any output, file, error or test output (the token tests of MIS-0040, extended to this path).
- `--checks` takes `github` only (another value: exit 2). `--checks github` with targets that name no workflow posts nothing and says so in one line.

### R5. Codes

From **CBK-0548** on (kept for CI reporting by `docs/ci.md`), each described once in `docs/ci.md` (the check runs) or `docs/run.md` (`--report-md`, live mode) by DEC-0039, and checked by the existing codes checks.

### R6. JSON

`codebase-run/1`'s `steps` (MIS-0050, MIS-0051) gain `conclusion` (the GitHub word), `title` (the phrase) and `posted` (present with `--checks github`: `true` when its check run was created). Optional, absent without a workflow target. Schema regenerated.

### R7. Common

The constraints G4 and G5 of MIS-0050 apply. No new third-party dependency (the ANSI sequences are two byte strings); if `COLUMNS` and a fixed default prove unusable, stop and ask rather than add a terminal crate.

## Spikes

S1, before R3: read GitHub's documentation of job summaries and record the limit (size per step, per job, and what GitHub does past it) as a fact in `research/github-reporting-limits.md`. Pass: a quoted, dated sentence with its URL. Fail (no documented limit found): use 1 MiB, record that it is an assumption, and say it in `docs/run.md`.

## Out of scope

Task logs in a check run or in the Markdown, check runs created live as each step starts, annotations per step, Windows live mode, a terminal UI framework, a second forge, the layers and the generated `check.yml` (MIS-0053), the cache's `(cached)` (MIS-0055).

## Context

DEC-0059 (the whole of it), DEC-0057, DEC-0058, DEC-0053, DEC-0033 (secrets); `design/06` §16; `design/08` §5.1; `design/10` §11 (accessibility); `docs/ci.md` (the token, the fallback, the codes), `docs/run.md` ("Output", "The run as JSON", "Annotations"); `research/github-reporting-limits.md`; MIS-0040 (its Log, its two reviews: the token through `GITHUB_API_URL`), MIS-0026 (the writer thread and its five output regressions found in review), MIS-0050, MIS-0051; `crates/codebase-report/src/checks.rs`, `crates/codebase-github/src/lib.rs`, `crates/codebase/src/run/output.rs`, `annotate.rs`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the model and its renderings | `cargo nextest run -p codebase-report --test steps`: for fixture outcomes covering every state and skip reason of DEC-0057 and DEC-0058 (a fan-out with a gate, a matrix over three projects with one failing, a `when` skip, a platform skip, a blocked step, a cancelled run, a flaky task, 51 instances), the final block, the transition lines, the Markdown and the check-run bodies equal their snapshots; a property test (fixed seeds, at least 500 outcomes) checks that the totals line counts every instance once, that every line holds its state's word, and that no output of a task (a canary line in every task's recorded output) ever appears in any rendering; a control character and a `|` in a step id are escaped in the text and the Markdown. |
| J2 | live and transition modes in a real run | `cargo nextest run -p codebase --test run_checks` (new): with `CODEBASE_TEST_TERMINAL=1` in a debug build, the bytes written for a fixture fan-out and gate contain the redraws (each frame equal to a golden frame once the escape sequences are split out), the task lines unchanged between them, and end with the final block; with a pipe and no variable, standard error holds the transition lines in an order consistent with the run and no escape byte (`0x1b`), standard output ends with the final block; `--plain` with the variable set gives the pipe form; a run of tasks only (no workflow) is byte-identical to before (the existing `run_*` goldens); exit codes unchanged in every case. |
| J3 | `--report-md` | in `run_checks`: two runs appending to one file give two headings and two tables (the first unchanged); the Markdown equals its golden; a report over the recorded limit is cut with its last row; an unwritable path gives the warning with its code and the run's exit code. |
| J4 | `--checks github` against a loopback server | `cargo nextest run -p codebase-github` and `-p codebase --test run_checks_github` (new), as MIS-0040's `check_annotate` does: one `POST` per instance with the exact bodies (golden), the pull-request `head_sha` rule, 51 instances giving one check run with the table; `403` gives the fallback line and the Markdown still written; a `5xx` retried once; a `3xx` not followed; the canary token appears in no output, file or test output, including through a hostile `GITHUB_API_URL`; the exit code equal with and without `--checks github` in every case. |
| J5 | documented, nothing else changed | `docs/run.md` (the report, live mode and its conditions, `--plain`, `--report-md`, the JSON), `docs/ci.md` (`--checks github`: what is posted, what never is, the fallback, the codes), `docs/cli.md`; the research fact of S1; `design/11` §2 if a crate's line changes; the full gate of MIS-0050 J5 clean, `examples/` unchanged. |

## Stop when

- Live mode cannot be drawn without a new dependency or `unsafe`.
- A token rule of `docs/ci.md` would have to change, or a second crate would have to send the token.
- An existing output of a run without workflow targets would change.
- S1 finds that GitHub truncates or rejects a step summary in a way that makes an appended report unreadable.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0059); `blocked` on `depends_on` (MIS-0051).
- 2026-12-04, coder: MIS-0051 is done on the base (bfd59eb); status set `running` as the orchestrator authorised. S1 passed: GitHub documents 1 MiB per step summary, upload fails past it (recorded in `research/github-reporting-limits.md`, F11).
- 2026-12-04, coder: J1 to J5 done, status set `review`. Tests first (report, run, github, CLI), then the code, one commit per milestone; the full gate ran at the end. Where the mission left room: a workflow of strings only has no steps in the plan (`codebase-plan` is outside `touches`), so it is not reported as checks; codes CBK-0548 to CBK-0552; `Event::StepFinished` added to the scheduler so that the live lines and the final report agree. `work/runs/MIS-0052/report.md` is not written: the harness refuses a subagent writing it, so the report is given inline in the hand-back.
- 2026-12-04, orchestrator: review round 1 not valid (B1 gate word while a needed step ran, B2 stale sentence in docs/run.md); fix round 1 fixed both and the newline of `--report-md`; round 2 valid. Leftovers in NB-0102.
