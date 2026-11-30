# MIS-0033 report (coder)

Branch `claude/mis-0033-workflows`, from the contract at b2eaeaf (main with MIS-0032 merged, plus the contract commit). No spike.

## What was built

**The rules of a workflow, in the contract (W1).** `crates/codebase-contract/src/workflow.rs` holds the pure function `workflow_problems(&Contract)`, the built-ins (`BUILTIN_PREFIX = "codebase:"`, `BUILTINS = ["check"]`) and `Step::of`, which reads a step as a built-in or a target. The problems are: a workflow named like a task (any key of `[tasks.<name>]` or of a `[project."x".tasks.<name>]`), a workflow with no steps, a step that names a workflow (itself included), a `codebase:` step that is no built-in (the message lists the built-ins). They share one new code, CBK-0539 (`codes::WORKFLOW`, the first free number after CBK-0538), with what, why, fix and a location (DEC-0039). `validate.rs` reports them for each text with its location (the key of the workflow, or the step's entry), so `codebase check`, `codebase plan` and `codebase run` refuse them with exit 2.

**The expansion (W2).** In `codebase-plan`, a target that is the name of a workflow stands for its steps (`select_target` in `graph.rs`). Each target step is resolved by the existing `target` function and its tasks join the roots; the plan is then built as before (closure over `needs`, the same order, ties by project then name). A step that selects nothing keeps the error of its target (CBK-0517 to CBK-0522), its `what` prefixed with ``workflow `w`, step n (`s`): `` and its origin set to the line of the step (`Sources::workflow`). The same `workflow_problems` runs on the merged contract, so a problem that only the merge of the layers shows is still refused (with exit 1 there: see the findings). Two optional fields were added to `codebase-plan/1`, nothing removed or renamed: `workflow_steps` on a task (`{workflow, position (from 1), step}`, sorted, the steps that selected it; absent when empty) and `builtins` on the plan (`{id, workflow_steps}`; absent when empty). A plan of targets that name no workflow is byte for byte what it was (the MIS-0025 expected files pass unchanged). `schema/codebase-plan-1.json` was regenerated with `cargo run -p codebase-plan --example generate-plan-schema`. The text output prints one line per built-in first, then the tasks.

**`codebase:check` (W3).** `codebase run` puts the built-ins first in the scheduler's list (project `""`, no `needs`, one slot, no retry, no timeout, no class) and shifts the positions of the tasks' `needs` by their number. `prepare` gives each one a process: `std::env::current_exe()` with the one argument `check`, no shell, at the repository root, with the environment of a task that adds nothing to `[env]` (`task_environment(base, inherited, [contract.env, None], files)`), and the forced strict PATH of every task. Its output prefix, summary line, exit-code handling, `--continue` and `--fail-fast` are those of any task. No second binary, no shell.

**Docs (W4).** `docs/plan.md` has a Workflows section (reading, union, the built-in, the step errors, CBK-0539, what is not supported with a pointer to `design/06` section 14) and the new JSON fields; `docs/run.md` a Workflows section (how `codebase:check` runs, its environment, the Windows limit) and a line in Limits; `docs/cli.md` and the `--help` of `plan` and `run` name workflows.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 union, de-duplicated, `needs` respected | `-p codebase-plan --test workflow`: `a_workflow_is_the_union_of_its_steps_planned_once_as_one_graph` (fixture `tests/fixtures/plan/workflow`, `steps = ["lint", "app#test", "tag:ui#build", "lib#lint"]`); `-p codebase --test plan_cli`: `a_workflow_is_planned_as_the_union_of_its_steps` (text equals `tests/expect/plan/workflow-check.txt` and `workflow-ci.txt`) | pass; failed before (0572c36: `check` read as a task name, CBK-0522) |
| J1 mixed command-line targets | `workflows_and_tasks_mix_on_the_command_line` (both test files) | pass; failed before |
| J1 JSON names the selecting steps, validates against the regenerated schema | `a_workflow_is_planned_as_the_union_of_its_steps` (validator on `schema/codebase-plan-1.json`), `codebase_check_is_a_built_in_step_with_no_project`; `the_committed_schema_is_the_generated_one` | pass |
| J1 errors of W1 with codes and step position | `-p codebase-contract --test workflows` (empty, shadowing, nesting, unknown built-in, a valid one); `-p codebase-plan --test workflow`: `a_step_that_selects_nothing_is_the_error_of_its_target_with_the_step` (CBK-0522, CBK-0519, CBK-0518 with step and line), `the_problems_of_a_workflow_in_the_merged_contract_are_refused`; `plan_cli`: `a_step_that_selects_nothing_exits_1_with_the_step`, `the_problems_of_a_workflow_are_contract_errors` (exit 2 and the location, for `plan` and for `check`) | pass; failed before |
| J2 the tasks of a workflow run once each, `codebase:check` included | `-p codebase --test run_workflow`: `a_workflow_runs_each_of_its_tasks_once_and_codebase_check` | pass on Linux; failed before (94496fe: `codebase:check` not run) |
| J2 a failing step, exit codes, a failing contract check | `a_failing_codebase_check_fails_the_run` (a `[[rule]]` requiring `README.md`: `codebase:check` failed with exit 1, the other task skipped, run exit 1; with `--continue` it runs) | pass; failed before |
| J2 `--continue`, `--fail-fast` | `continue_and_fail_fast_act_on_the_tasks_of_a_workflow` | pass (already after J1: a workflow of tasks only) |
| J2 strict environment | `codebase_check_runs_under_the_strict_environment` (Unix: a decoy version-control program first on the PATH of `codebase run`, in the test's own directory, passing through to the real one only for `codebase run` itself; `codebase check` must not reach it) | pass; failed before |
| J2 three systems | CI on the pull request | see the PR |
| J3 documented | `plan_cli`: `the_workflows_are_documented` (CBK-0539 described once in `docs/plan.md`; the three docs name `codebase:check`, `matrix`, `when`, `design/06` section 14) | pass; failed before (1924794) |
| J3 nothing else changed | MIS-0025 and MIS-0026 tests unchanged and passing; `cargo nextest run --workspace --locked` (which also runs `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` through the tests of `xtask`); clippy; fmt | 1153 passed, 9 skipped; clippy and fmt clean |

"Failed before" was run at each tests commit, whose code is the code before the milestone. These are new features; no check guards a bug fix.

## Tests fixed after their commit

- `crates/codebase-contract/tests/workflows.rs`, `a_workflow_named_like_a_task_is_refused`: the workflow `lint` had the step `lint`, which also names the workflow itself (a second, correct CBK-0539). The step is now `app#e2e`.
- `crates/codebase-plan/tests/workflow.rs`, `the_problems_of_a_workflow_in_the_merged_contract_are_refused`: adding a workflow `lint` also made step 1 of the fixture's `check` name a workflow (two correct errors). The case uses `test` instead.

No assertion was changed; only the input was wrong.

## Choices where the contract left room

- The built-in is not a `Task` of `tasks` but an entry of a separate optional `builtins` list: a `Task` requires a project, a command and a `cwd` that the built-in does not truly have, and the contract forbids changing required fields. `codebase run` still runs it as a task.
- The problems of W1 that need no workspace (shadowing, nesting, empty, unknown built-in) are contract errors in the validator, so `codebase check` reports them; one code covers the four. A step that selects nothing is a plan error with the existing codes.
- A workflow problem stops every plan, whatever the targets, as any contract error does. A workflow that is not named is not planned and its target steps are not resolved.
- A workflow name is compared with every declared task name, not only the tasks some project has: stricter, and checkable in the contract alone.
- A built-in is a step only: `codebase run codebase:check` on the command line is unchanged (no task of that name).
- `codebase:check` gets exactly the strict environment of a task with no `env`; the PATH is not widened for it. On Windows that means it fails (below).
- Built-ins come first in the scheduler's list and in the summary; the scheduler still takes ready tasks by chain length first.

## Findings (NB-0051)

- On Windows the strict PATH is `%SystemRoot%\System32`, which does not hold the version-control program `codebase check` needs, so `codebase:check` fails there; the tests check that it does, and `docs/run.md` says so. Not a regression (the feature is new); making it work needs a decision.
- A workflow problem that only the merge with a layer shows is reported by `plan` and `run` with exit 1, not by `codebase check` (exit 2 for the same problem in one text): the merge code was outside the mission's paths.
- `codebase:check` does not always start first: nothing orders steps in the `design/02` form.

## Not done

Nothing of the contract. `design/06` section 14 (ordering, `matrix`, `when`), other built-ins, hooks and `--skip-if-only` are out of scope.
