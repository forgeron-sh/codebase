# MIS-0035 review (reviewer, light lane)

Branch `claude/mis-0035-workflow-hardening` at 2bce5f6, draft PR #56. Contract `work/missions/MIS-0035-workflow-hardening.md`, report `work/runs/MIS-0035/report.md`.

## Verdict: valid

No blocking finding. Every milestone line has a check that reads true and that failed before the change (replayed below).

## Commands

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1160 passed (1 slow), 9 skipped |
| CI run 46612802621 (`pull_request`, head 2bce5f6) | ubuntu-2404 success (job 142522062528), macos-15 success (job 142522062512), windows-2025 success (job 142522061889) |

## Milestones

| Line | Covering check | Read and replayed |
| --- | --- | --- |
| J1, layer workflow vs repository task, and the reverse | `crates/codebase/tests/plan_cli.rs` `a_workflow_problem_of_the_merged_contract_is_a_contract_error` (3 cases, `check` / `plan lint` / `run lint`, exit 2, CBK-0539, `-->` origin with the layer, nothing on stdout) | yes; the origin binary (origin/main) gives exit 0 for `check` on the same layouts (my replay, below) |
| J1, valid merged contract unchanged | `a_valid_merged_contract_with_a_workflow_passes_check`, plus every existing check/plan/run test unchanged | yes; my replay case D below is byte-identical between origin/main and the branch |
| J2 K2 | `crates/codebase/tests/run_workflow.rs` `the_other_tasks_of_a_workflow_keep_the_strict_environment`, `--jobs 1` and `--jobs 4` | mutation replayed by me: fails (below) |
| J2 K3 | `plan_cli.rs` `the_plan_json_tells_consumers_to_run_the_builtins_too`; `docs/plan.md` paragraph of `--format json` | yes (a text check, which is what K3 asks) |
| J2 K4 duplicated step and 10 000 steps | `crates/codebase-plan/tests/workflow.rs` `a_duplicated_failing_step_points_at_its_own_line`, `a_duplicated_step_of_the_merged_contract_points_at_its_own_line`, `ten_thousand_failing_steps_finish_quickly_each_at_its_line` | replayed at 07c6847 (tests, old code): the three fail, 5 others pass |
| J3 | nextest, clippy, fmt above; deny, lint-selftest, `shop --check` by CI | CI green on the three systems |

## What I tried to break

All in a scratch directory outside the repository, with the branch binary and an origin/main binary built from `git archive origin/main`.

1. **K1 through layers of `extends`** (5 layouts, each run with `check`, `check --format json`, `plan lint`, `run lint`, `commit-msg`):
   - A: two layers, layer 1 `ci = ["all", "all"]`, layer 2 `ci = ["x", "all"]`, repository workflow `all`. Branch: exit 2 for all five commands, two CBK-0539, origins `rules/two/rule.toml:10 (layer path:layer2)` and `rules/flow/rule.toml:10 (layer path:layer)`. origin/main: `check` and `commit-msg` exit 0, `plan`/`run` exit 1 with both errors at `rules/two/rule.toml:10`.
   - B: a repository step naming a layer workflow: `codebase.toml:7`, exit 2 everywhere (main: 0/0/1/1/0).
   - C: layer vs layer (layer 1 workflow `check`, layer 2 task `check`): origin in layer 1, exit 2 (main: 0/0/1/1/0).
   - D: a valid merged contract with workflows in two layers and the repository, `codebase:check` included: `check`, `check --format json`, `plan check`, `plan check --format json`, `plan ci`, `commit-msg` give byte-identical output and exit codes on main and the branch.
   - E: three problems at once: all reported, `error: 3 problems`, exit 2.
   Nothing broke. The `--format json` of `check` prints the contract error as text on stderr with empty stdout, as every other contract error already does (`workspace::fail`).
2. **K2 under mutation.** In a scratch copy of 2bce5f6, `crates/codebase/src/run/prepare.rs` changed so every task gets `inherited.clone()`: the test fails at `--jobs 1` with "the task packages/a#show | inherited CBWF_STRICT_CANARY". The check can fail.
3. **K4 before/after and cost.** At 07c6847 the three K4 tests fail; the 10 000-step test took 1.2 s with the old code, so the 60 s bound does not by itself catch the quadratic scan (the report and NB-0053 say so); the line assertions are what fail.

## Exit 2 for `plan` and `run`

Consistent. `design/03` section 6 and DEC-0039's contract-error class give exit 2 to an invalid contract; the `docs/plan.md` exit table already said "a workflow problem of CBK-0539 included" for exit 2, and only the paragraph saying "exit 1" for the merged case contradicted it. That paragraph, `docs/run.md` (exit 2 row) and `docs/cli.md` now agree. The contract allowed the earlier meeting ("the report says which exit code they give"), and the report does.

## Process

Tests before code (31fc0e2 before 8144344; 07c6847 before ca61a84). No test changed after its commit. Touched files are inside `touches` (plus `work/runs/`, the notebook and the mission's status and Log). No decision edited; the mission contract only got its status and Log. No dependency added (`Cargo.toml`, `Cargo.lock` unchanged). `examples/` untouched. No secret.

## Notebook candidates (non-blocking)

- `crates/codebase-plan/src/sources.rs` `Sources::steps`: when a step is duplicated in one layer and also present in a later layer, the merged positions come from the first layer but the n-th occurrence rule sends the first occurrence to the later text. Layout A: merged `ci` step 1 (layer 1's first `all`, line 9) is reported at `rules/two/rule.toml:10`, step 2 at `rules/flow/rule.toml:10`. Distinct lines, better than before (both at layer 2), but step 1's line is that of the later text. A provenance-aware merge would be needed to be exact.
- `codebase commit-msg` now exits 2 on a merged workflow problem too (it shares the loader). Coherent with a one-text CBK-0539, which it already refused, but `docs/cli.md` names only `check`, `plan` and `run`.
- A step list written on one line (`steps = ["check", "check"]`) gives the same line twice: correct, but no column, so the two cannot be told apart by origin alone (only by "step 1"/"step 2" in the message).
- Already in NB-0053: tool commands (`tool add`, `tool check`, `setup`, `exec`) still accept a merged workflow problem; the 60 s bound is a guard, not a check of the fix; the positive half of K2 is Unix-only.
