+++
id = "MIS-0121"
title = "The scheduler runs persistent tasks: dependants wait for readiness, a service is stopped when nothing needs it, a failure stops the services, an exclusive task runs alone"
initiative = "INI-0017"
status = "done"
depends_on = []
decided = ["DEC-0080", "DEC-0057", "DEC-0065"]
touches = ["crates/codebase-run/", "crates/codebase/src/run/", "docs/run.md", "work/initiatives/INI-0017-long-running-tasks.md", "work/notebook/", "work/runs/MIS-0121/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

The state machine of `codebase-run` (no process, no clock, no thread of its own) knows persistent tasks. A task has a lifetime kind (`Ordinary`, `Service`), a readiness (`AtStart` or `Probe` with a timeout), a `held` flag (the run was asked for it by name) and an `exclusive` flag. `Executor` gets a way to ask whether a running task is ready. The scheduler: starts the tasks that need a service when it is ready, times it out when it is not ready in time, ends a service that nothing needs any more (state `stopped`), fails a service that ends by itself, stops the services after a failure, and never starts anything beside, or while, an exclusive task runs. Tested entirely with a fake executor.

## Why

DEC-0080 sections 2 to 4 and 6. The decisions of the run (what starts when, failures, Ctrl-C) are in this crate on purpose (`docs/run.md`); the binary only gives it processes. Doing it here, with a fake executor, makes every case deterministic. It does not depend on the contract data (MIS-0120): the binary converts later (MIS-0122).

## Constraints

- Types (`types.rs`): `Task` gains `kind: Kind` (`Ordinary`, `Service { held: bool, ready: Readiness }`) and `exclusive: bool`; `Readiness` is `AtStart` or `Probe { timeout: Millis }`. Defaults must keep every existing call and test working with at most the addition of the new fields (a `Default` or constructor, the coder's choice). `State` gains `Stopped` (a service stopped because nothing needs it any more; it counts as passed, as `Ok`, for `Outcome::exit_code`, for steps and for `blocked_by`). `Event` gains `Ready { task, at }`. `Stop` gains `Done` (the reason of that stop). `Executor` gains `fn ready(&mut self, handle: &mut Self::Handle) -> Readiness` answering `Pending`, `Ready` or `Failed(String)`, with a default that answers `Ready` (an ordinary executor needs nothing), polled where `poll` is, never blocking. An executor that does not know services keeps working unchanged.
- A service: started once (attempt 1, no retry; `retries` is not read for it); its timeout is the readiness timeout and only counts until it is ready; it takes its `cpus` slots from start until it ends. Tasks that need it are ready when it is (`Event::Ready` is emitted once, and a service with `AtStart` is ready when started). A service that is not ready at its timeout is stopped (`Stop::Timeout`) and ends `TimedOut`; its dependants are skipped as for a failure (`Skip::Blocked`). A `Failed(text)` from the executor ends it `Failed` with that text.
- A service that ends by itself (any exit) after it started ends `Failed` (`AttemptEnd::Failed`, the executor's text) unless the scheduler asked it to stop. A service that the scheduler stopped for `Stop::Done`, `Stop::Interrupt` or `Stop::FailFast` ends `Stopped`, `Interrupted` and `Interrupted`. After the termination request the usual grace and kill apply.
- When a service that is not `held` has had every task that needs it (directly) end, or be skipped, the scheduler asks it to stop (`Stop::Done`); a service no task needs and that is not `held` is stopped once it is ready (it was run for nothing: the binary never builds such a plan). A `held` service runs until Ctrl-C, a failure that stops the run, or its own end. A run finishes when no task runs and none can still start; services never keep a finished run alive on their own once every held service has ended.
- Failure policy: when a task fails under `Stop` (the default), the scheduler also asks every running service to stop (`Stop::FailFast`) at once, since a service never finishes by itself; under `Continue` services keep running and tasks that do not depend on the failure run; under `FailFast` as today. A service stopped this way ends `Interrupted`, as a task stopped by `--fail-fast` does.
- Exclusive: a task with `exclusive = true` starts only when nothing runs (no task, no service) and no attempt is waiting for a retry; while it runs nothing else starts, and the others wait in the queue as they do for a slot. It does not wait for a slot of a class differently from other tasks. Two exclusive tasks never run together.
- Steps (DEC-0057): a step with a service task ends when its tasks have ended (`Stopped` counts as success); the report is unchanged otherwise.
- `crates/codebase/src/run/` is touched only for what the new types force (the binary's `Executor` implementation, the matches on `State` and `Event`, the summary word `stopped`, the run JSON `state` text): it builds ordinary tasks with the defaults and behaves exactly as today; no persistent task is started there yet (that is MIS-0122). `docs/run.md` gets nothing but the word `stopped` in the list of states.
- Library rules of `AGENTS.md` (no `unwrap`, no indexing), no new dependency. The scheduler stays deterministic: no clock but the executor's.

## Out of scope

Probes, processes, output, JSON schema of the run (beyond the `stopped` text), conversion from the plan, the terminal, `restart_on_change`.

## Context

DEC-0080; `docs/run.md` ("Output", exit codes) for what the binary prints; `crates/codebase-run/src/{types,schedule}.rs` and `tests/{schedule,steps,restored,waiting}.rs` (the fake executor, `Options::record_events`); how `fail_fast`, `interrupt`, `timeouts_and_kills` and `finish_waiting` work today; DEC-0057 for steps.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | readiness: dependants wait for a service to be ready | `cargo nextest run -p codebase-run --test services`: a service with `AtStart` lets its dependant start at once; with `Probe` the dependant starts only after the fake executor answers `Ready` and `Event::Ready` is emitted once, in order; `Failed(text)` ends it failed and skips the dependants; no readiness in time ends it `TimedOut` after `Stop::Timeout` and the grace and kill, dependants skipped |
| S2 | lifetime of a service | the same test file: a service that is not `held` is asked to stop (`Stop::Done`) when its last dependant has ended or been skipped and ends `Stopped`, and the run exits 0; a `held` service runs until a fake Ctrl-C (`Interrupted`, exit 130); a service that exits by itself ends `Failed` and is not retried; a service takes its `cpus` slots (a second task waits when `jobs` is 1) |
| S3 | failure and `--continue` | the same test file: under `Stop` a failing task makes the running services stop (`Interrupted`) and nothing new starts; under `Continue` services keep running and independent tasks still run; under `FailFast` as before; steps with a service task report `success` when it is `Stopped` |
| S4 | exclusive tasks | `cargo nextest run -p codebase-run --test exclusive`: an exclusive task waits for every running task to end, nothing starts while it runs, two exclusive tasks never overlap, a retry of the exclusive task does not let another task in between, an interrupted run skips it like any other; and `cargo nextest run -p codebase-run` passes as a whole, and `cargo clippy -p codebase -p codebase-run --all-targets -- -D warnings` is clean |

## Stop when

- A guarantee of `docs/run.md` (the order of lines, the summary, the exit codes) cannot hold with the new states without a change to the binary's output: record which, stop.
- `State::Stopped` forces a change to a public JSON schema that a golden pins (`schema/codebase-run-1.json`): record it and leave the schema change to MIS-0122 (not a reason to stop if the binary's own test for the `state` text still passes).

## Log

- 2026-12-05 coder: S1 to S4 built on branch `mis-0121` (types, tests, scheduler). Status `review`. See `work/runs/MIS-0121/report.md`; the schema of the run JSON is untouched (`StateName::Stopped` is skipped in it until MIS-0122).
- 2026-12-05, reviewer: one blocking finding (B1), a hang under `--continue` with one slot, fixed in one round (`work/runs/MIS-0121/fix-round-1.md`). Status `done`.
