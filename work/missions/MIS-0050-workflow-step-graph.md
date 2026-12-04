+++
id = "MIS-0050"
title = "Workflow steps as a graph: table steps, `needs` between steps, gates, and the state of each step in the plan, the scheduler and the run JSON"
initiative = "INI-0012"
status = "review"
depends_on = []
decided = ["DEC-0057", "DEC-0056", "DEC-0039", "DEC-0021", "DEC-0055"]
touches = ["crates/codebase-contract/", "schema/codebase-1.json", "crates/codebase-plan/", "schema/codebase-plan-1.json", "crates/codebase-run/", "schema/codebase-run-1.json", "crates/codebase-observe/src/", "crates/codebase/src/main.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/run/", "crates/codebase/src/check.rs", "crates/codebase/src/extends.rs", "crates/codebase/src/affected.rs", "crates/codebase/src/workspace.rs", "crates/codebase/tests/", "tests/fixtures/contract/", "tests/fixtures/plan/", "tests/fixtures/run/", "tests/fixtures/observe/", "tests/expect/plan/", "tests/expect/run/", "tests/expect/observe/", "docs/plan.md", "docs/run.md", "docs/cli.md", "docs/observe.md", "design/11-architecture-and-codebase.md", "xtask/", "examples/", "Cargo.lock", "work/notebook/", "work/runs/MIS-0050/"]
risk = "T2"
needs_owner = []
+++

## Objective

A workflow step is a string, as today, or a table with an `id`, `targets` and `needs` (DEC-0057). `needs` between steps orders groups of tasks: no task of a step starts before every step it needs has succeeded. A step with `targets = []` is a gate. `codebase plan` shows the steps, their `needs` and their tasks; `codebase run` runs them with every existing rule of the run (strict environment, slots, classes, `--continue`, `--fail-fast`, `--affected`, `--observe`, retries, timeouts, Ctrl-C), and the run JSON gives each step its state (`success`, `failure`, `timed_out`, `cancelled`, `skipped` with its reason). A workflow written as a list of strings plans and runs byte for byte as today. `matrix` and `when` are MIS-0051; the check report (live and final lines, Markdown, check runs) is MIS-0052.

## Why

INI-0012's first exit criterion needs a gate that waits for `fmt`, `clippy` and `test` running together (DEC-0056, DEC-0057). Everything after it (matrix instances, `when` skips, the check report, the cache keying task instances) builds on steps being nodes of the plan with a state. It is T2: it changes the scheduler that starts the user's processes and the state machine that decides when they start and when they are stopped (the class of MIS-0026).

## Constraints

### G1. The contract

- `Workflow.steps` (`crates/codebase-contract/src/schema.rs`) holds a string or a table per entry; the table has exactly `id`, `targets`, `needs` (and nothing else in this mission: `matrix` and `when` are refused as unknown keys until MIS-0051, with the existing unknown-key error and its suggestion). `[[workflows.<name>.steps]]` (an array of tables) reads the same. `schema/codebase-1.json` is regenerated from the types (never edited by hand) and keeps validating every existing fixture contract.
- The rules of DEC-0057 1, 2, 5 and 8 that need no workspace are contract problems, found by `codebase_contract::workflow_problems` (or its successor) and reported by `codebase check` and by every command that loads the contract (the shared loader of MIS-0035 and MIS-0036), with exit 2: an `id` that is not valid; two tables with one id in one text, or a table whose id is the text of a string step of that text; `needs` naming no step of the workflow; a step needing itself; a cycle among the `needs` of steps (one line per step of the cycle, each with the entry and its line); a gate (`targets = []`) with no `needs`; an empty `targets` entry string. Each problem has its own code, from **CBK-0566** on (the first free number after CBK-0565; CBK-0580 to CBK-0599 are kept for observe), described once in `docs/plan.md` (DEC-0039: code, what, why, fix, docs, location). The existing problems of CBK-0539 keep their code and their messages.
- Across `extends`: steps are merged by id in the order of first appearance; a later text's table with an id already listed replaces it whole; a string listed again is a no-op (today's rule). Each step keeps the provenance (text and line) of the entry it comes from, by the merge's own rule as MIS-0036 did for strings. A problem that only the merge shows is found after the merge, as MIS-0035 does.

### G2. The plan

- A step's tasks are those its targets select, read as `codebase plan` reads targets (the existing errors CBK-0517 to CBK-0522 for a target that selects nothing, prefixed with the workflow and the step as today). The tasks they need through task `needs` are planned and do not belong to the step unless selected. A task selected by two steps is one task, in both.
- The plan holds the steps of the planned workflows as nodes with no process: for each step, its id, workflow, position, targets, `needs`, tasks (positions or ids), whether it is a gate, and its provenance. A task of step S waits for each step S needs; a step waits for its tasks. No edge from every task of T to every task of S is materialised: a workflow of 200 tasks per step and 10 steps must plan in time of the order of its tasks plus its steps (J2 measures it).
- A cycle through tasks and steps together is a plan error (exit 1, as task cycles are), reported with one line per task or step, the entry that makes it need the next (task `needs` or step `needs`) and where it is written.
- `codebase-plan/1` gains an optional top-level `steps` array, present only when a target is a workflow **with at least one table step or one `needs`**, so that every existing golden stays byte-identical; each task gains nothing new (its `workflow_steps` field of MIS-0033 keeps its meaning). The schema is regenerated by the existing generator. The text form adds, only in that same case, one line per step before the tasks: `step <workflow>/<id>  needs <ids>` or `gate <workflow>/<id>  needs <ids>`, followed by its tasks count.
- With `--affected`: the affected filter of MIS-0039 applies to tasks as today; a step left with no task is kept in the plan, marked `not_affected` (it will be skipped). `codebase:check` keeps its rule (kept when one path changed).

### G3. The scheduler (`codebase-run`)

- The state machine gains step nodes (barriers): no process, no slot, no class, no timeout, no attempt. A barrier ends when every task of its step has ended; a task of a step S becomes ready when its task `needs` have succeeded **and** every step S needs has ended counting as passed (DEC-0057 6). It stays pure: no process, no clock, no thread (MIS-0026's shape); the existing fake-executor tests pass unchanged.
- Step states are computed by the crate, from the states of the tasks, by the precedence of DEC-0057 6 (`cancelled`, `failure`, `timed_out`, `skipped`, `success`), with the skip reasons `blocked` (naming the first step or task that blocked it), `after_failure` and `not_affected` (`when` and `platform` come with MIS-0051). A gate is `success` when every step it needs counts as passed, `failure` otherwise, `cancelled` when the run was interrupted before its needs ended.
- Failure handling is unchanged for tasks: default stop, `--continue`, `--fail-fast`, Ctrl-C (130). A task that never starts because a step it waits for does not count as passed is `skipped` with the reason `blocked` and names the step (`needs step fmt, which failed`): the per-task summary line of such a task is the only change of the text output in this mission.
- `codebase-run/1` gains an optional `steps` array, present only under the condition of G2: `workflow`, `id`, `gate`, `state`, `reason` (for a skip: `blocked` with `by`, `after_failure`, `not_affected`), `tasks` (ids), `duration_ms` (first start to last end; absent for a gate and a skipped step). The schema is regenerated (`cargo run -p codebase-run --example generate-run-schema`).

### G4. What stays as it is

- A workflow of strings without `needs`: the plan JSON, the plan text, the run's output, its summary, its JSON and its exit codes are byte-identical to today on the three systems (the existing goldens are the check, and none of them may change).
- The strict environment, the PATH, `codebase:check`'s own environment, the slots and classes, retries, timeouts, Ctrl-C, reports, `--json`, `--annotate github`: unchanged, and unchanged for tasks of steps.
- `--observe`: tasks run one at a time as today, in an order that respects the barriers; a barrier takes no snapshot.

### G5. Common

- Rules of `AGENTS.md`: no `unsafe`, no `unwrap`, `expect`, `panic` or indexing in library code, no new third-party dependency, exact versions. Codes by DEC-0039.
- CI portability lessons of MIS-0025 to MIS-0049: fixture tasks run copies of the test binary re-run on a named test (as `run_*` tests do), never `#!/bin/sh`; goldens LF only, durations masked by the existing helper; no helper unused on a platform under `-D warnings`; imports of `#[cfg(unix)]` code inside it; short temporary paths; git repositories made in temporary directories with `user.name`, `user.email`, `commit.gpgsign=false`, `core.autocrlf=false` set per repository. `cargo fmt --all` before every push.
- Targeted commands while iterating (`cargo nextest run -p codebase-contract -p codebase-plan -p codebase-run`, `-p codebase --test <name>`), the full gate once before `review` (`work/FLOW.md`).

## Spikes

None. The one open point of reading, whether the pinned `toml` (1.2.2) reads an inline table that spans several lines (TOML 1.1), is a question for the Log, not a gate: the docs show the forms that work.

## Out of scope

`matrix`, `when`, `--platform` on `plan` (MIS-0051); the check report in the terminal, `--report-md`, `--checks github` (MIS-0052); the layers and the generated CI (MIS-0053); the cache (INI-0004); conditions on another step's outcome, `continue-on-error`, outputs between steps, nested workflows; other built-in steps; a terminal UI.

## Context

DEC-0057 (the whole of it), DEC-0056, DEC-0039; `design/06` §3, §11, §14, §16; `design/02` lines 160 to 185; `docs/plan.md` ("Workflows", "Output"), `docs/run.md` ("Workflows", "Failures, retries, timeouts", "The run as JSON"), `docs/observe.md` ("Attribution"); MIS-0033, MIS-0035, MIS-0036 (Logs and reviews: the provenance of merged steps, NB-0056); `crates/codebase-contract/src/schema.rs` (`Workflow`), `workflow.rs`, `merge.rs`; `crates/codebase-plan/src/graph.rs`, `types.rs` (`WorkflowStep`, `Builtin`, `Plan`); `crates/codebase-run/src/schedule.rs`, `types.rs`, `document.rs`; `crates/codebase/src/run/mod.rs`, `plan.rs`, `check.rs`.

## Milestones and acceptance checks

Each check is written first and fails before the code; a check that cannot fail before (a byte-identity check) is shown failing by a temporary mutation named in the report.

| Id | Result | Check |
| --- | --- | --- |
| J1 | the contract reads steps as tables and refuses what DEC-0057 refuses | `cargo nextest run -p codebase-contract` and `-p codebase --test contract_cli`: a contract with mixed string and table steps, and one with `[[workflows.check.steps]]`, parse to the same model; every problem of G1 gives its own code (from CBK-0566), its line and exit 2 from `codebase check` and from `codebase plan`, `run` and `exec` (the shared loader); `matrix` and `when` give the unknown-key error; the cycle message lists every step of the cycle with its line; across two layers, a repository table replaces a layer's table of the same id and keeps the repository's line, and a repeated string is a no-op; `schema/codebase-1.json` equals the generated one and validates every contract of `tests/fixtures/`; each new code appears once in `docs/plan.md` (the existing codes check). |
| J2 | the plan holds the steps | `cargo nextest run -p codebase-plan` and `-p codebase --test plan_cli`: fixtures `tests/fixtures/plan/steps-*` (a fan-out of three steps and a gate; a task in two steps; a step whose target needs a task of no step; a cycle through a task and a step; a step left empty by `--affected`) give `tests/expect/plan/steps-*.{json,txt}` byte for byte; the JSON validates against the regenerated `schema/codebase-plan-1.json`; every existing plan golden is unchanged; a generated workflow of 10 steps of 200 tasks each, each step needing the previous one, plans in under 1 s in a release build and the plan holds no task-to-task edge for step `needs` (asserted on the plan's edges). |
| J3 | the scheduler respects barriers and gives each step its state | `cargo nextest run -p codebase-run`: with the fake executor, no task of a step starts before every task of each step it needs has ended successfully; a failure in T skips the tasks of S with the reason `blocked` naming T, and S is `skipped`/`blocked`; a gate is `success` when its needs passed, `failure` when one failed, `cancelled` on Ctrl-C; `--continue` runs every step that depends on no failure and `--fail-fast` terminates the running tasks; a step with no task (`not_affected`) counts as passed for its dependants and its gate; a task in two steps runs once and counts in both; property test with at least 1,000 generated step graphs from fixed seeds (seed printed on failure): at every event the slot bound holds, no task starts before its barriers, every step's final state is the function of its tasks' states of DEC-0057 6 (an oracle written in the test), and the same input gives the same event sequence; every existing `codebase-run` test passes unchanged. |
| J4 | `codebase run` runs a step graph with real processes | `cargo nextest run -p codebase --test run_workflow` (extended) and `--test run_steps` (new): a fixture workflow `codebase:check`, `fmt`, `clippy`, `test` and a gate needing them, where each task writes a marker file and a step needing the gate checks that every marker exists, passes; a failing `clippy` fails the run (exit 1), skips the step after the gate with `blocked`, and the gate is `failure` in `--json`; `--continue` and `--fail-fast` as in J3; `--affected --base` on a change that reaches only `test` runs `test`, the other steps are `not_affected` and the gate passes; `--observe` runs the same graph one task at a time and reports the same writes as before; the strict environment of a task of a step is exactly that of a task outside a workflow (the `run_env` canary test, extended to a step task); the run JSON validates against the regenerated `schema/codebase-run-1.json`; every existing `run_*` and `observe_*` golden is unchanged; on the three systems in CI. |
| J5 | documented, nothing else changed | `docs/plan.md` (steps as tables, `needs`, gates, the merge by id, the codes, the plan's `steps`), `docs/run.md` (barriers, step states and reasons, the run JSON's `steps`, the changed skip line), `docs/cli.md`, `docs/observe.md` (order under `--observe`) say what G1 to G4 say, and the "not supported" sentences name only what is left (`matrix`, `when`); `cargo nextest run --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check` (no diff in `examples/`) and `codebase check` on this repository are clean. |

## Stop when

- An existing golden of `plan`, `run` or `observe` must change for a workflow of strings without `needs`.
- A field of `codebase-plan/1`, `codebase-run/1` or `codebase-1.json` must change its meaning or shape (only additive, optional fields are allowed).
- Barriers cannot be added to `codebase-run` without giving it a process, a clock or a thread.
- The merge of `extends` cannot keep a step's provenance without changing the provenance of string steps that MIS-0036 fixed.
- A rule of DEC-0057 turns out to contradict another (a state that the precedence does not decide): record the case in the Log and ask; do not add a rule that is not in DEC-0057.

## Questions this contract leaves to the coder's reading of the code

Answer each in the Log, choosing the most conservative reading that works cleanly:

1. Whether the pinned `toml` reads a multi-line inline table, and which forms `docs/plan.md` shows.
2. Where step nodes live in `codebase-plan`'s `Plan` (a new list beside `tasks` and `builtins`, or a node kind) and how `codebase-run` receives them, with the smallest change to the existing types.
3. How `codebase:check` (a built-in with no project) is a member of a step and a target of `needs`.
4. How the step of a task skipped `after_failure` is reported when some of its tasks had already succeeded.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0056, DEC-0057); `ready`.
- 2026-12-04, coder: J1 to J5 done in five commits (not pushed); `review`. Answers to the four questions:
  1. The pinned `toml` 1.2.2 (TOML 1.1) reads multi-line inline tables and trailing commas; `docs/plan.md` shows the inline table form, the multi-line form and `[[workflows.<n>.steps]]`.
  2. The plan has a new optional list `Plan.steps` beside `tasks` and `builtins` (absent for a workflow of strings). `codebase-run` receives `Step { workflow, id, gate, tasks, needs }` by position through the new `run_steps`, `run` being `run_steps` with no step; `PlanError` gained `step: bool`. Reports are a separate `StepOutcome`, so `Outcome` literals in existing tests did not change.
  3. A step lists the ids of its tasks, `codebase:check` included, so the built-in is a task like any other (built-ins come first in the scheduler's tasks); a step that needs `codebase:check` names the string step whose id is that text.
  4. A step with some tasks succeeded and others skipped `after_failure` is `skipped` with `blocked` when a skipped task names a step or a task, else `after_failure`; a failed or timed out task wins over it (precedence of DEC-0057 6).
  Decisions where the contract left room: a step with no task that is no gate (`--affected`) is `skipped`/`not_affected` and counts as passed; a gate takes the state of the steps it needs (`cancelled` if one is); a task that waits for a dead step is `skipped` with `blocked_by_step` (JSON `skipped.reason`) and text `needs step X, which failed|timed out|was cancelled|was skipped`; step contract codes are CBK-0566 to CBK-0572; cycles among steps are contract errors, cycles through tasks and steps are plan errors (CBK-0521, exit 1).
  Limits: the API tests of J1 to J3 could not be committed apart from the code they test (they do not compile without it); the CLI tests were checked on the old code (11 of 16 fail there). Windows and macOS were not run. `cargo deny check` and `cargo xtask lint-selftest` were not run (not installed here or out of the gate asked by the orchestrator).

- 2026-12-04, coder: writing work/runs/MIS-0050/report.md was refused by the tool; the report is in the hand-back text.
- 2026-12-04, coder: fix round 1 (B1, B2 and the checks and notes of the review) done; see work/runs/MIS-0050/fix-round-1.md; `review`.
- 2026-12-04, coder: fix round 2 (B3) done; see work/runs/MIS-0050/fix-round-2.md; `review`.
