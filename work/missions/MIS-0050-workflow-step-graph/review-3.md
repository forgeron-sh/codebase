# MIS-0050 review, round 3 (reviewer, full lane, fresh reviewer, last round)

Reviewed: `claude/optimistic-ptolemy-frzxhv` at head 7d64e2a (fix commits 1687490, f3791bf, 7d64e2a; round 2 reviewed 8d8350d).

## Verdict: valid

B3 is fixed. No blocking finding. This is round 3, and nothing blocks, so the mission is not set `blocked` by this review.

## B3, re-verified from my own scratch repository

Scratch git repository outside this one, built from `tests/fixtures/plan/workflow-layered` (a layer rule defining tasks `lint` and `test` and workflow `ci` = string `lint`, table `unit`, gate `done` needing both), `codebase lock`, then each repository text run with `check`, `plan ci`, `plan mine` and `run ci` (the debug binary of 7d64e2a).

| Case (repository text, always with `extends`) | Result |
| --- | --- |
| D. two tables with one id, in `ci` (the layer also defines `ci`) | CBK-0567, exit 2, all four commands. B3 fixed. |
| K. string `lint` and a table with id `lint`, same text | CBK-0567, exit 2, all four. B3 fixed. |
| C. a table that needs itself | CBK-0569, exit 2, all four. |
| T. two tables with one id in a workflow the layer does not define | CBK-0567, exit 2 (same as with the workflow defined by the layer: the outcome no longer depends on that). |
| A. `unit` needs `lint`, which only the layer defines | passes: `check` 0, `plan ci` 0, `run ci` reaches the PATH check (CBK-0533, exit 4, my sandbox has no `lint` command). B1 still fixed. |
| B. `steps = ["!lint"]` (the layer's `unit`/`done` now need a missing step) | CBK-0568, exit 2, from `check`, `plan`, `run`. |
| E and R. `unit` needs `done`, `done` needs `unit` (cycle created by the merge) | CBK-0570, one error per step of the cycle (4 diagnostics with lines and layer), exit 2. |
| M. repository removes the only string step of the layer's workflow (`!lint`, layer `ci = ["lint"]`) | CBK-0539 "has no steps", exit 2: an empty workflow after the merge is found. |
| N. `steps = []` in the text when the layer defines `ci` | exit 0: the merged workflow is the layer's, valid (correct: the empty list is skipped per text). |
| `["!lint", { id = "lint" }]`, repository string `lint` over a layer table `lint`, `["lint", "lint"]` | valid, exit 0 (a removal then a table, a string over a table and a repeated string are legal). |
| F, G, Q, S. id `a b`; gate with no `needs`; empty target; a table replacing the gate with an unknown need | CBK-0566, CBK-0571, CBK-0572, CBK-0568, exit 2. |
| `codebase:bogus`; a step naming a layer workflow; a task named like a layer workflow | CBK-0539, exit 2 (found after the merge). |
| a layer text that holds two tables with one id, repository with no workflow | exit 2 (CBK-0411, the layer fragment is validated on its own). |

### The per-text split in `validate.rs` against DEC-0057 and G1 / J1

`workflow_problems` (`crates/codebase-contract/src/workflow.rs`) is one function over a contract; for a text with `extends`, `Checker::workflows` (`validate.rs:448-473`) now skips `codes::WORKFLOW` (CBK-0539), `STEP_UNKNOWN_NEED` (CBK-0568) and `STEP_CYCLE` (CBK-0570), and keeps CBK-0566, 0567, 0569, 0571, 0572. The merged contract is checked with the whole function in `extends.rs::merged_workflows`, so each skipped rule is still enforced after the merge. I read each rule for what it needs:

- CBK-0566 (id), 0567 (duplicate id, table id equal to a string of the same text), 0569 (self need), 0571 (gate with no `needs`), 0572 (empty target entry): each reads one entry or the entries of one text. A later text's table replaces a step whole, so the entry's own `needs` and `targets` are the merged ones: the per-text answer is the merged answer. Correctly kept.
- CBK-0568 (unknown need): needs the ids of the whole workflow (a layer may define the step). Correctly skipped. In the code the unknown need is also left out of the graph, so no cycle is derived from it.
- CBK-0570 (cycle): needs the whole graph. Correctly skipped.
- CBK-0539 (workflow named like a task, no steps, a target that names a workflow): needs the tasks and workflows of the layers. Correctly skipped. One part of it depends on the text alone: "`codebase:<x>` is no built-in". It is skipped per text, but still found after the merge (case `codebase:bogus`, exit 2), so no command misses it; only `check --contract` on a text with `extends` does not show it, which `docs/cli.md` now states in general terms ("the names and targets of CBK-0539"). Not in a milestone line, not blocking.
- I found no rule that is kept per text and depends on the whole workflow (none wrongly refuses a valid merged workflow: cases A, N and the `!lint` plus table case pass), and no skipped rule that the merge fails to catch.

## Fix scope

`git diff 8d8350d 7d64e2a`: `validate.rs` (19 lines), `crates/codebase/tests/plan_steps.rs` (the new test), `docs/cli.md`, `docs/plan.md`, the mission Log line, `work/runs/MIS-0050/` (fix-round-2.md, review-2.md). All inside `touches`. No decision or mission contract edited, no `Cargo.toml` or `Cargo.lock`, no `examples/`, no schema, nothing else in library code. No assertion weakened: only one test was added. The test commit 1687490 contains only `plan_steps.rs`; replayed on the code before the fix (8d8350d with that test file), `a_text_with_extends_keeps_its_own_step_rules` FAILS (the first case, CBK-0567: `codebase lock` exited 0), so the check can fail.

One limit of that test: it asserts `codebase lock` exits 2, not `check` or `plan`. I ran `check`, `plan` and `run` myself (table above): all exit 2 with the code. Not blocking: `lock` loads the contract through the same shared loader.

## Commands (my own run, no CI, as ordered by the coordinator)

On 7d64e2a, own `CARGO_TARGET_DIR` outside the repository (removed afterwards):
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0 (36 s, warm after fmt).
- `cargo nextest run --workspace --locked`: 1507 tests run, 1507 passed, 10 skipped, 126.6 s of test time (about 250 s with the build).
- `cargo xtask shop --check`: exit 0. `codebase check` on this repository: 0 errors, 0 warnings, 1 info, 16 rules. `cargo deny check`: advisories, bans, licenses, sources ok. `cargo xtask lint-selftest`: passed.
- Mission tests by name, 5 rounds in a row (`-p codebase-contract --test steps -p codebase-plan --test steps -p codebase-run --test steps -p codebase --test plan_steps --test run_steps --test run_steps_modes --test run_workflow --test run_env`): 66 passed, 0 failed, 5 of 5. Test time 1.22, 1.20, 1.22, 1.16, 1.13 s.

## Byte identity against the old binary

fc9c293 in a scratch worktree with its own target dir, against the new binary: 121 comparisons of stdout, stderr and exit code (`check`, `check --contract`, `plan`, `plan --format json`, and for every workflow found plus `check`, `ci`, `test`, `lint`, `build`, `nosuch`: `plan <name>`, JSON, `--affected --base HEAD`, on `examples/shop`, `examples/shop-rust` and this repository; then `check`, `plan`, `plan --format json`, `plan check`, `plan ci` on each older `tests/fixtures/plan/*` that is not `steps-*`): 0 differences.

## Milestone table

| Id | Covering check (read) | Result |
| --- | --- | --- |
| J1 | `crates/codebase-contract/tests/steps.rs`, `crates/codebase/tests/plan_steps.rs` including `a_repository_text_may_need_a_step_only_its_layer_defines` and `a_text_with_extends_keeps_its_own_step_rules` | holds, B3 included (my cases D, K, C, T above) |
| J2 | unchanged since round 1 | covered |
| J3 | `crates/codebase-run/tests/steps.rs` (property test, mutations checked in round 2) | covered |
| J4 | `run_steps.rs`, `run_steps_modes.rs`, `run_workflow.rs`, `run_env.rs` | covered |
| J5 | docs; the new sentences in `docs/cli.md` and `docs/plan.md` match `validate.rs` (the list of skipped and kept codes is exact) | covered, gate clean |

## Notebook candidates (non-blocking)

1. `codebase check --contract` on a text with `extends` also skips "`codebase:<x>` is no built-in", which depends on the text alone (it is found after the merge by every other command). Either keep that sub-rule per text or say so in `docs/cli.md`.
2. The B3 test checks `codebase lock` only; asserting the same code from `check` and `plan` would pin the shared loader per command.
3. CI is switched off for this repository: nothing here cites a run.
