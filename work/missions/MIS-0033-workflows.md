+++
id = "MIS-0033"
title = "Workflows: `codebase run check` runs the steps of `[workflows.check]` as one graph"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0032"]
decided = ["DEC-0021", "DEC-0039"]
touches = ["crates/codebase-plan/", "crates/codebase-contract/", "crates/codebase/src/plan.rs", "crates/codebase/src/run/", "crates/codebase/src/main.rs", "crates/codebase/tests/", "crates/codebase-plan/tests/", "tests/fixtures/", "tests/expect/", "schema/", "docs/plan.md", "docs/run.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A workflow of the contract (`[workflows.<name>] steps = [...]`) is a named list of targets that `codebase plan <name>` and `codebase run <name>` expand into one graph, as `design/02` (lines 173 and 344) shows it: `codebase run check` runs every task the steps name, in the order the graph allows, with the strict environment, the broker and the summary of `codebase run`. The step `codebase:check` runs the repository's own `codebase check` as a task of that graph. This is the form a repository like Forgeron needs for `codebase run check`; nothing more.

## Why

INI-0003's exit criteria name workflows, and `design/02` makes `codebase run check` the entry point that replaces the owners' `bun run check` and pre-push scripts. The contract already parses `[workflows.<name>] steps` (`crates/codebase-contract/src/schema.rs`, `Workflow { steps: Vec<String> }`, since MIS-0001) but nothing reads it: today `codebase run check` only finds tasks named `check`.

The two design files disagree. `design/02` gives `steps` as strings run "as a graph"; `design/06` §14 gives steps as objects with ordering between steps, `matrix` and a CEL `when`, and calls them "the most speculative part" (`design/12` §3.4). The owner's standing instruction for autonomous work is the most conservative choice that works cleanly: this mission builds the `design/02` form, which the contract schema already holds and the owners' repositories need, and leaves `design/06` §14 (ordering between steps, `matrix`, `when`) out, to be decided when a repository needs it.

## Constraints

- **W1, what a step is.** A step is a target exactly as `codebase plan` reads one (`name`, `project#name`, `selector#name`), or the built-in `codebase:check`. A step naming nothing (a task no project has, a selector that selects nothing) is the error `codebase plan` gives for that target today, reported with the workflow and the step's position. A workflow with no steps is an error. A workflow name that is also a task name of any project, or a step that names a workflow, is a contract error (DEC-0039, a new code from the first free `CBK-` number): no shadowing, no nesting.
- **W2, expansion.** `codebase plan <name>` and `codebase run <name>`, when `<name>` is a workflow, plan the union of the targets of its steps, de-duplicated, as one graph: no ordering between steps beyond the `needs` of the tasks. Several targets on the command line may mix workflows and tasks; the union again. `codebase plan --format json` shows each task once and names, in a new optional field of the plan's JSON (`codebase-plan/1`, an optional field added, nothing removed; the schema regenerated, not edited by hand), the workflow steps that selected it.
- **W3, `codebase:check`.** It is a task with no project, run by `codebase run` like any other (same summary, same output prefixes, same exit-code handling): the current `codebase` binary, `check` with no other argument, at the repository root, under the strict environment of the run. It has no `needs` and nothing needs it. In `codebase plan` it appears as `codebase:check`. Any other `codebase:` step is an error that lists the built-ins (only `check` in this mission).
- **W4, docs.** `docs/plan.md`, `docs/run.md` and `docs/cli.md` say how workflows are read, the built-in, the errors, and that `matrix`, `when` and ordering between steps are not supported (with a pointer to `design/06` §14).
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. Owner's standing instruction: the most conservative choice where this contract leaves room; Windows is not a priority but must not regress. The CI portability lessons of MIS-0026 to MIS-0032; `cargo fmt --all` before every push.

## Spikes

None.

## Out of scope

`design/06` §14: ordering between steps, `matrix`, `when` in CEL, a step as an object. Other built-ins (`codebase:lock`, `codebase:check --delegates`...). `[hooks]` and `--skip-if-only` (`design/02` line 351). A cache. Forgeron's own switch.

## Context

`design/02-contract-codebase-toml.md` (lines 160 to 185 and 330 to 352), `design/06-engine.md` §2, §3, §14; `crates/codebase-contract/src/schema.rs` (`Workflow`); `crates/codebase-plan/` (targets, `plan`, the JSON of the plan); `crates/codebase/src/plan.rs`, `crates/codebase/src/run/`; `docs/plan.md`, `docs/run.md`; MIS-0025, MIS-0026 (Logs and reviews); NB-0036, NB-0038 to NB-0041.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a workflow expands into one plan | `cargo nextest run -p codebase-plan` and `-p codebase --test plan_cli`: a fixture repository with `[workflows.check] steps = ["lint", "app#test", "tag:ui#build"]` plans the union, de-duplicated, with `needs` respected; mixed command-line targets; the JSON names the selecting steps and validates against the regenerated schema; the errors of W1 (empty workflow, unknown step, workflow named like a task, a step naming a workflow, an unknown `codebase:` built-in) with their codes and the step's position (fails before: `check` is read as a task name) |
| J2 | `codebase run <workflow>` runs it, `codebase:check` included | `cargo nextest run -p codebase --test run_cli` (or a new `run_workflow` test): the tasks of the workflow run once each, a failing step fails the run with the existing exit codes, `--continue` and `--fail-fast` behave as for tasks, and `codebase:check` runs the binary's own `check` (a fixture repository whose contract check passes, and one where it fails) under the strict environment; on the three systems in CI |
| J3 | documented, nothing else changed | the docs of W4; the plan and run tests of MIS-0025 and MIS-0026 pass unchanged; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

Expanding a workflow needs the contract schema to change (it already has `steps`); `codebase:check` cannot run as a task without a second binary or a shell; the plan's JSON needs a field removed or renamed.

## Log

- 2026-11-30, coder: started on `claude/mis-0033-workflows`. No spike.
- 2026-11-30, coder: J1, J2, J3 done; new code CBK-0539 (contract). `codebase:check` fails on Windows for want of `git` on the strict PATH (checked by the tests, documented). Findings in NB-0051. Report in `work/runs/MIS-0033/report.md`. Status `review`.
- 2026-11-30, orchestrator decision, 2026-11-30: CI `check (windows)` failed at f42b039 (job 142126864950): under the strict PATH `codebase:check` found no `git` (CBK-0203). Under the owner's standing delegation (most conservative, works cleanly, Windows must not regress), and overriding the words "under the strict environment of the run" of W3: `codebase:check` is Codebase's own subcommand, not a task of the repository, so it runs with the environment and PATH that `codebase run` received, exactly as a direct `codebase check` would; the rest of W3 stands.
- 2026-11-30, coder: round 2 for that decision (`run_workflow`: `codebase_check_runs_with_the_environment_of_codebase_run`, failing on the previous code; the Windows end-to-end test now expects success). `docs/run.md`, `docs/plan.md`, `docs/cli.md`, NB-0051 updated. Status `review`.
- 2026-11-30, reviewer (fresh, light lane, `work/runs/MIS-0033/review.md`, 963dc08): valid, no blocking finding, judged against the contract as amended by the orchestrator decision above. fmt, clippy clean; nextest 1153 passed, 9 skipped; CI green on the three systems at fe43bf0. Expansion held for overlapping selectors, a task selected by three steps, `needs` across steps, cycles reached through a workflow and 10 000 steps (plan 0.2 s, run 0.3 s); only `codebase:check` inherits the environment (canaries absent from every other task at `--jobs 1` and `--jobs 4`); the plan JSON is byte-identical without workflows.
- 2026-11-30, orchestrator: done. A workflow problem visible only after merging a layer is refused by `plan` and `run` (exit 1) but not reported by `codebase check`, where W1's "contract error" would say exit 2: not blocking (no milestone names the exit code, the fix is outside the touches), left for the owner in NB-0051. Review candidates in NB-0052.
