+++
id = "MIS-0123"
title = "`codebase run` gives the terminal to an `interactive` task: nothing prefixed, nothing beside it, Ctrl-C goes to the task"
initiative = "INI-0017"
status = "done"
depends_on = ["MIS-0121", "MIS-0122"]
decided = ["DEC-0080", "DEC-0063", "DEC-0039", "DEC-0065"]
touches = ["crates/codebase/src/run/", "crates/codebase/tests/", "docs/run.md", "docs/cache.md", "docs/plan.md", "work/initiatives/INI-0017-long-running-tasks.md", "work/notebook/", "work/runs/MIS-0123/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A task with `interactive = true` runs with the terminal's standard input, output and error, no prefix and no capture, in the foreground process group of the terminal, never cached, and alone (the `exclusive` flag of MIS-0121). At most one is selected per run. Ctrl-C reaches it directly and ends the run as for any task (exit 130); Codebase never signals its own group.

## Why

DEC-0080 section 6: a REPL, a prompt, a dev server with keyboard shortcuts, `npm init`, a test runner in watch mode. They cannot be prefixed or captured, and they cannot share the terminal with another task.

## Constraints

- Preparation (`prepare.rs`): more than one interactive task in the selected plan is an error with a code of the range CBK-0690 to CBK-0694 reserved here, exit 1 as the other plan problems of `run`, described in `docs/run.md` with what, why and fix; the check runs with the others, before any task starts. `--json`, `--report-md`, `--annotate` and `--checks` work; the log of an interactive task is not in the run JSON (it says `interactive = true` and that there is no log). With `--observe`, the task is observed as others when it ends.
- Process: stdin, stdout and stderr are inherited, no reader thread, no `process_group(0)`; the termination request after a Ctrl-C goes to the child's pid only, and the kill after the grace to the same pid; when the interactive task is also persistent and held, it runs until it ends or Ctrl-C. The interactive task is started only after the output writer has flushed what other tasks printed, and nothing is printed by Codebase on its streams while it runs but a line before it starts (`codebase: <id>: interactive, the terminal is yours`) and its end.
- Cache: `uncacheable`, reason `interactive`, in `docs/cache.md`. The task is never replayed from the store, and a task that needs it is cached as before (its outputs are what a dependant reads).
- Documentation in `docs/run.md` ("Long-running tasks" gets "Interactive tasks"), `docs/plan.md` (the field is acted on), `docs/cache.md`.
- Tests have no terminal: they check what a pipe can show (no prefix, the bytes written by the task reach the run's standard output unchanged, stdin is the run's stdin, exclusivity by timestamps, Ctrl-C by SIGINT sent to the run's process group, exit 130, no process left). A real pseudo-terminal check is a manual step, written in the Log by the coder and run once by hand on the machine of the mission (`script -qec "codebase run ..." /dev/null` on Linux is enough; its result is in the report).
- Library rules of `AGENTS.md`; no new dependency.

## Out of scope

A pseudo-terminal of Codebase's own, tasks that read the terminal in parallel, watch mode, Windows console handling beyond compiling and clippy clean.

## Context

DEC-0080; MIS-0121 (`exclusive`) and MIS-0122 (services, readiness, the process code and its tests); `crates/codebase/src/run/{process,prepare,output}.rs`; `crates/codebase/tests/run_signals.rs`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| I1 | the plan to the scheduler, one interactive task at most | `cargo nextest run -p codebase --test run_interactive`: two interactive tasks selected is the new code and starts nothing; one is converted as `exclusive` and never cached (`uncacheable`, reason `interactive`) |
| I2 | the terminal is inherited | the same test file: the task's output has no prefix and reaches standard output byte for byte, the task reads the run's standard input, other tasks that need it start after it and nothing runs beside it (timestamps), the line `codebase: <id>: interactive, ...` appears once |
| I3 | Ctrl-C and shutdown | the same test file: SIGINT to the run's process group ends an interactive task that does not catch it and one that does (exit 130 both), no process is left, the test's own process group is never signalled by the run; an interactive and persistent held task ends the run when it ends |
| I4 | docs and gate-ready | `docs/run.md`, `docs/plan.md`, `docs/cache.md` say it, every new code is documented (the test of codes passes), the manual pty check is in the report, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `codebase check --strict` exit 0 |

## Stop when

- The foreground group cannot be kept without a terminal API outside `std` (a `tcsetpgrp` call): record why, stop (the owner decides whether a dependency such as `libc` is accepted).
- A task started in the foreground group makes the run's own Ctrl-C handling signal it twice: record the case and the fix attempted, stop.

## Log

- 2026-12-05 coder: I1 to I4 built on branch `mis-0123`; manual pty check done (see the report). Status `review`. See `work/runs/MIS-0123/report.md` and `work/notebook/NB-0131-mis-0123-leftovers.md`.
- 2026-12-05, reviews: MIS-0122 and MIS-0123 valid (`work/runs/MIS-0122/review.md`, `work/runs/MIS-0123/review.md`); status `done`.
