+++
id = "MIS-0035"
title = "Hardening the workflows: `codebase check` reports the merged contract's workflow problems, and the leftovers of MIS-0033"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0033"]
decided = ["DEC-0021", "DEC-0039"]
touches = ["crates/codebase/src/check.rs", "crates/codebase/src/extends.rs", "crates/codebase-plan/", "crates/codebase-contract/", "crates/codebase/tests/", "crates/codebase-plan/tests/", "tests/fixtures/", "tests/expect/", "docs/plan.md", "docs/run.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A workflow problem (CBK-0539) that appears only once the layers of `extends` are merged with the repository's contract is reported by `codebase check` with exit 2, as the same problem inside one text already is, and not only by `plan` and `run` with exit 1. The review leftovers of MIS-0033 are closed: a regression test for the strict environment of the other tasks of a workflow, the plan JSON's `builtins` documented for consumers, the line of a duplicated step, and the cost of finding step lines.

## Why

NB-0051 and NB-0052. W1 of MIS-0033 calls these problems contract errors, and DEC-0039 gives contract errors exit 2; today a repository whose layer declares `[workflows.check]` while the repository declares a task `check` passes `codebase check` and fails `codebase run check`. The owner asked for the hardening missions to be run in autonomy, with the most conservative choice that works cleanly; Windows must not regress.

## Constraints

- **K1, `codebase check` and the merged contract.** After the layers are merged (`crates/codebase/src/check.rs`, `load_contract_with_fragments`, or the place the coder finds is shared by `check`), the workflow problems of the merged contract are found by the same function `plan` uses (`workflow_problems`, `crates/codebase-plan/src/graph.rs` `workflow_errors`; move or expose it, no second implementation) and reported as diagnostics with CBK-0539 and exit 2, naming the text and line of the workflow or step as `plan` does. A contract valid today with no merged workflow problem gives the same output and exit code as before (the existing check tests unchanged). Only CBK-0539 problems are added to `check` in this mission. `plan` and `run` keep their behaviour (they may now meet the error earlier, through the shared loading: then they report it as `check` does, and the report says which exit code they give; the existing plan and run tests stay green or the change is named in the report).
- **K2, the strict environment of the other tasks.** A test in `crates/codebase/tests/run_workflow.rs`: a workflow with `codebase:check` and a normal task; a canary variable set in the test's environment reaches `codebase:check` (as MIS-0033 decided) and does not reach the normal task, at `--jobs 1` and `--jobs 4`. It must fail if the normal task inherited the environment (show it by a temporary mutation and say so in the report).
- **K3, the plan JSON for consumers.** `docs/plan.md` says that built-in steps are listed under `builtins`, not `tasks`, and that a consumer that runs a plan must run both.
- **K4, step lines.** The line of each step in an error is found without a quadratic scan (`crates/codebase-plan/src/sources.rs`), and a duplicated step points at its own position, not the first occurrence. The number and text of the errors do not change otherwise (no cap). Test: a workflow with the same failing step twice names two different lines; a 10 000-step workflow with failing steps finishes within a generous bound.
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0033; `cargo fmt --all` before every push.

## Spikes

None.

## Out of scope

`codebase:check` as a command-line target, ordering between steps, `matrix`, `when` (`design/06` §14), narrowing the environment of `codebase:check`, capping the number of errors, any other merged-contract check in `codebase check`.

## Context

NB-0051, NB-0052; `crates/codebase/src/check.rs`, `extends.rs`; `crates/codebase-plan/src/graph.rs`, `sources.rs`; `crates/codebase-contract/src/workflow.rs`; `crates/codebase/tests/run_workflow.rs`, the check and plan tests; `docs/plan.md`, `docs/run.md`, `docs/cli.md`; MIS-0033 (Log, `work/runs/MIS-0033/`).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `codebase check` reports the merged workflow problems | a fixture with a layer declaring `[workflows.check]` and a repository task `check` (and the reverse): `codebase check` exits 2 with CBK-0539 and the origin; a valid merged contract unchanged (fails before: exit 0) |
| J2 | the leftovers of MIS-0033 | K2 test (fails under the mutation), K3 docs, K4 tests (fails before: same line twice) |
| J3 | nothing else changed | `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` clean; CI green on the three systems |

## Stop when

K1 needs the merge of `extends` to change, or `check` to reach the network where it did not; the shared function cannot be reached from `check` without a dependency cycle between crates.

## Log

- 2026-12-01, coder: started on `claude/mis-0035-workflow-hardening` from 95ed663. No spike.
- 2026-12-01, coder: J1 and J2 done, J3 clean locally (nextest 1160 passed, 9 skipped; clippy, fmt, deny, lint-selftest, shop --check). The merged workflow problems are checked in `check.rs` `load_contract_with_fragments` by `codebase_plan::workflow_errors`: `check`, `commit-msg`, `plan` and `run` exit 2 (`plan` and `run` gave 1). No stop condition met. Findings in NB-0053, report in `work/runs/MIS-0035/report.md`. CI runs on pull requests only: status stays `running` until the pull request's CI is green on the three systems.
- 2026-12-01, orchestrator: CI green on the three systems at 2bce5f6 (`ci` 46612802621). Status `review`.
- 2026-12-01, reviewer (fresh, light lane, `work/runs/MIS-0035/review.md`, a2d348c): valid, no blocking finding. fmt, clippy clean; nextest 1160 passed, 9 skipped. K1 held through five layouts of `extends` (layer against repository both ways, layer against layer, a duplicated step across two layers, three problems at once) for `check`, `check --format json`, `plan`, `run` and `commit-msg`; a valid merged contract gives byte-identical output and exit codes against `main`. The K2 test fails under the mutation; the K4 tests fail on the old code. Exit 2 for `plan` and `run` agrees with `design/03` §6 and the exit table of `docs/plan.md`.
- 2026-12-01, orchestrator: done. `plan`, `run` and `commit-msg` now exit 2 (not 1) for a workflow problem of the merged contract, through the loader they share with `check`; accepted as the reading of DEC-0039 the contract asked for. `main` (MIS-0034) merged into the branch before the merge. Review candidates in NB-0056.
