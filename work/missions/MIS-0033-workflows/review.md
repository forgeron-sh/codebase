# MIS-0033 review (reviewer, light lane)

Commit reviewed: fe43bf0 on `claude/mis-0033-workflows` (PR #55). Standard: the mission as amended by the orchestrator decision of 2026-11-30 in its Log (`codebase:check` runs with the environment of `codebase run`, not the strict one).

## Verdict: valid

No blocking finding. One deviation from the words of W1 (a workflow problem that only the merge of layers shows exits 1, and `codebase check` misses it) is real, documented by the coder, outside the mission's `touches` to fix, and makes no milestone line false: see N-1.

## Commands (Linux, local)

| Command | Result |
| --- | --- |
| `cargo fmt --check` | clean (exit 0) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean (exit 0) |
| `cargo nextest run --workspace --locked` | 1153 run, 1153 passed (1 slow), 9 skipped (exit 0); includes `cargo deny check`, `lint-selftest` and `shop --check` through the `xtask` tests |
| CI at fe43bf0 | `check` success on ubuntu-2404, macos-15 and windows-2025 |

## Milestones

| Id | Line | Covering check | Holds |
| --- | --- | --- | --- |
| J1 | union, de-duplicated, `needs` respected | `codebase-plan --test workflow`: `a_workflow_is_the_union_of_its_steps_planned_once_as_one_graph` (fixture `tests/fixtures/plan/workflow`, `lint` and `lib#lint` overlap); `plan_cli`: `a_workflow_is_planned_as_the_union_of_its_steps` (text equals `tests/expect/plan/workflow-*.txt`) | yes |
| J1 | mixed command-line targets | `workflows_and_tasks_mix_on_the_command_line` (both crates) | yes |
| J1 | JSON names the selecting steps, valid against the regenerated schema | `a_workflow_is_planned_as_the_union_of_its_steps` (validator), `codebase_check_is_a_built_in_step_with_no_project`, `the_committed_schema_is_the_generated_one` | yes |
| J1 | W1 errors with codes and step position | `codebase-contract --test workflows` (empty, shadowing, nesting, unknown built-in); `plan_cli`: `a_step_that_selects_nothing_exits_1_with_the_step`, `the_problems_of_a_workflow_are_contract_errors` (exit 2, `plan` and `check`); `codebase-plan`: `a_step_that_selects_nothing_is_the_error_of_its_target_with_the_step`, `the_problems_of_a_workflow_in_the_merged_contract_are_refused` | yes (merged case: N-1) |
| J2 | tasks run once each, `codebase:check` included | `run_workflow`: `a_workflow_runs_each_of_its_tasks_once_and_codebase_check` (each output line once, 5 ok; Windows included) | yes |
| J2 | a failing step fails the run, existing exit codes | `a_failing_codebase_check_fails_the_run` (exit 1, skip reason, `--continue`) | yes |
| J2 | `--continue`, `--fail-fast` | `continue_and_fail_fast_act_on_the_tasks_of_a_workflow` | yes |
| J2 | `codebase:check` is the binary's own `check`, environment as amended | `codebase_check_runs_with_the_environment_of_codebase_run` (Unix shim logs the parent pid and a canary; fails on the previous code per the report) | yes |
| J2 | three systems | CI at fe43bf0, the three `check` jobs green | yes |
| J3 | docs of W4 | `plan_cli`: `the_workflows_are_documented`; `docs/plan.md`, `docs/run.md`, `docs/cli.md` read | yes |
| J3 | MIS-0025/0026 tests unchanged | `git diff origin/main...HEAD`: `plan_cli.rs` additions only (179/0), `run_cli.rs` and the existing `tests/expect` untouched; workspace suite green | yes |

## Process checks

- Tests before code: 0572c36 before d9906cc (J1), 94496fe before 95c87ee (J2), 1924794 before 0879f25 (J3), d922197 before fe43bf0 (round 2).
- Tests changed after their commit: two inputs in d9906cc, named in the report; `run_workflow.rs` rewritten in d922197 for the orchestrator decision, described in the report's Round 2 section but not in its "Tests fixed after their commit" list (N-4). No assertion weakened beyond what the decision changed (the Windows branch now expects success, which is stronger).
- Files: every code, test, fixture, schema and doc path is inside `touches`; the rest is `work/` (mission status and Log, NB-0051, report). No decision edited; the mission's contract sections unchanged. The MIS-0032 diff in the range comes from the merge of main (b2eaeaf).
- No dependency added (`Cargo.toml`, `Cargo.lock` unchanged); `examples/` unchanged; no secret in the diff.
- Schema: `schema/codebase-plan-1.json` gains `builtins`, `Task.workflow_steps`, `$defs.Builtin`, `$defs.WorkflowStep`; nothing added to `required` of existing objects, nothing removed; `the_committed_schema_is_the_generated_one` checks it is generated.

## What I tried to break (scratch repositories in `mktemp -d`, a copy of this branch's debug binary)

1. **Expansion.** `steps = ["lint", "tag:x#lint", "p/a#lint", "tag:x&!tag:y#build", "e2e", "codebase:check", "codebase:check"]` over three projects: each task once, `p/a#lint` carries steps 1, 2 and 3, `codebase:check` once with positions 6 and 7. `plan check check lint p/c#build`: the union; a task selected only from the command line has no `workflow_steps`. `needs` crossing steps (`z` needs `p/b#y` needs `p/c#x`; steps `z` and `p/b#y`): planned and run in order, exit 0. A step that selects nothing on some projects (`tag:x#e2e`, only `p/b` has `e2e`): plans `p/b#e2e`, exit 0, as the same target does today. Steps that select nothing (`p/c#e2e`, `nope`, `tag:zz#build`): CBK-0522, CBK-0522, CBK-0519, each prefixed with the workflow and position, exit 1. A cycle reached only through a workflow: CBK-0521, exit 1 (the cycle check is whole-graph, as before, so `plan ok` reports it too). `codebase:check` on the command line: CBK-0522, exit 1, as documented.
2. **Cost.** 10 000 steps (`lint` repeated; or mixed `lint` / `p/a#build` / `*#lint` / `codebase:check`): `plan` 0.2 s, JSON 0.2 to 0.3 s (3 MB: each task lists every step selecting it), `check` 0.08 s, `run` 0.3 s (7 tasks, exit 0). 10 000 failing steps: 1.2 s, 50 001 lines of errors, exit 1 (N-3).
3. **W1 errors.** A workflow named like a `[tasks.x]` task and like a `[project."p/c".tasks.x]` task, nesting (a step naming another workflow and its own), an empty workflow, steps `codebase:lock`, `codebase:` and `codebase:check ` (trailing space): all CBK-0539 with the line and column of the key or step, exit 2 for both `plan` and `check`; an empty workflow also stops a plan of another workflow, as any contract error does.
4. **Merged contract.** A layer (`path:layer`, locked) giving task `check`, the repository declaring `[workflows.check]`: `codebase check` exit 0 with nothing reported; `codebase plan check` and `codebase run check` CBK-0539, exit 1, nothing runs. Workflow in the layer, task in the repository: same, origin at the layer's line. A valid workflow given by a layer plans normally.
5. **Environment leak.** Workflow `["codebase:check", "envdump", "p/a#after"]`, both tasks running `env`, two canary variables set on `codebase run`: the canaries are absent from the whole output at `--jobs 1` and `--jobs 4`; the tasks' PATH is the strict `/usr/bin:/bin`; `codebase:check` ok. The `strict` flag only gates `forced` (PATH, `GOTOOLCHAIN`; `crates/codebase/src/run/process.rs:187`) and is `true` for every repository task (`crates/codebase/src/run/prepare.rs:590`); only the built-in gets `inherited` (`prepare.rs:565`).

## Judgements on the orchestrator's points

1. **Expansion correctness**: holds in every case tried; union and de-duplication by task key, every selecting step recorded, no ordering between steps, cost linear on the success path.
2. **W1 errors**: right code, position and exit 2 within one contract. The coder's finding is accurate: a problem that only the merge of layers shows exits 1 and `codebase check` does not see it. W1 calls these "a contract error", and every other contract error exits 2 and is reported by `codebase check`, so this deviates from W1's words (N-1). It is safe (plan and run refuse), documented in `docs/plan.md`, and its fix belongs in `crates/codebase/src/extends.rs` or `check.rs`, outside `touches`; no milestone line names the exit code, so it does not block.
3. **`codebase:check` environment**: only the built-in inherits; a canary through normal tasks of the same workflow stays absent. No test on the branch asserts that absence in a workflow (N-2).
4. **Plan JSON**: optional fields only (`skip_serializing_if = "Vec::is_empty"`), schema regenerated and checked; a plan with no workflow is byte-identical (`plan lint --format json` has neither key; MIS-0025 expected files unchanged). A consumer that runs `tasks` alone would skip `codebase:check` (N-5).

## Findings

None blocking.

## Notebook candidates

- **N-1** `crates/codebase-plan/src/graph.rs:474` (`workflow_errors`), `crates/codebase/src/plan.rs:73`: a workflow problem visible only after merging layers exits 1 from `plan` and `run` and is missed by `codebase check` (exit 0), where W1 says "contract error". The fix (validate workflows on the merged contract, exit 2) is outside this mission's touches. Already in NB-0051; worth an owner's decision.
- **N-2** `crates/codebase/tests/run_workflow.rs:225`: the round-2 test proves the built-in inherits, but nothing asserts that a normal task of the same workflow keeps the strict environment (canary absent, strict PATH). Verified by hand here; worth a regression test now that `process.rs:187` filters `forced` per task.
- **N-3** `crates/codebase-plan/src/sources.rs:196`: the origin of a failing step is found by a linear `position` over the steps (quadratic over many failing steps: 1.2 s at 10 000), and the first equal text wins for a duplicated step; errors are not capped (50 001 lines). Cosmetic.
- **N-4** `work/runs/MIS-0033/report.md`: the "Tests fixed after their commit" list omits the round-2 rewrite of `run_workflow.rs` (d922197), which the Round 2 section does describe.
- **N-5** `crates/codebase-plan/src/types.rs:171`: `codebase:check` is in `builtins`, not `tasks`; a consumer of `codebase-plan/1` that executes `tasks` would silently not run it. Worth a sentence for consumers in `docs/plan.md`.
