# MIS-0035 report (coder)

Branch `claude/mis-0035-workflow-hardening`, from the contract at 95ed663. No spike. Light lane (T1).

## What was built

**K1, `codebase check` and the merged contract.** The function that `codebase plan` used for the workflow problems of the merged contract, `workflow_errors` in `crates/codebase-plan/src/graph.rs`, now takes the merged contract, its problems (from `workflow_problems` of `codebase-contract`) and the indexed texts of the merge, and is exposed once as `codebase_plan::workflow_errors(contract, sources)` in `lib.rs`. That public entry runs `workflow_problems` first and returns at once, without parsing or indexing any text, when there is no problem, so a valid contract costs what it did. `codebase_plan::plan` calls the same inner function; there is no second implementation.

`crates/codebase/src/check.rs`, `load_contract_with_fragments`, calls it right after the merge of `extends` (`merged_workflows`), with the layers' fragments then `codebase.toml` as sources, prints each error as `codebase plan` prints it (`Error::render`: code, what, `--> <file>:<line>` with `(layer <source>)` for a fragment, why, fix, docs; then `error: N problems` when there are several) and returns exit 2 (`EXIT_CONTRACT`). This loader is shared by `codebase check`, `codebase commit-msg`, `codebase plan` and `codebase run` (through `plan::build`), so the four meet the problem at the same place and give the same output and exit code. No dependency was added: `codebase` already depended on `codebase-plan`. Nothing in the merge or in the resolution of the layers changed, and `check` reaches no network it did not reach before.

**Exit codes of `plan` and `run` for a merged workflow problem: 2 now, was 1.** They meet the error in the shared loading, before the plan is built, and report it as `check` does. No existing plan or run test asserted the old exit 1 for this case (only `docs/plan.md` said it), so every existing test is unchanged and green. `docs/plan.md`, `docs/run.md` (the exit 2 row) and `docs/cli.md` say so.

**K2, the strict environment of the other tasks.** `crates/codebase/tests/run_workflow.rs`, `the_other_tasks_of_a_workflow_keep_the_strict_environment`: a workflow `["codebase:check", "show"]` over two projects, where `show` is the fixture tool printing the names of its variables (`env` action). The canary `CBWF_STRICT_CANARY=seen` is set on the `codebase run` process; at `--jobs 1` and `--jobs 4` the run succeeds, `codebase:check` is `ok`, each `show` task printed its names and the canary is not among them. On Unix, a `git` shim in the test's own directory, first on the PATH of the run, logs its parent pid and the canary: a line from a process other than `codebase run` itself carrying the canary shows that the child `codebase check` received it. On Windows only the negative half runs (no shim). The failure messages leave out the `var NAME=value` lines the tasks print, so a failing run does not copy values of the environment into the test output.

Mutation: with `crates/codebase/src/run/prepare.rs` changed by hand to give every task `inherited.clone()` instead of `task_environment(...)`, the test fails at `--jobs 1` ("the task packages/a#show | inherited CBWF_STRICT_CANARY"); the change was reverted and never committed.

**K3, the plan JSON for consumers.** `docs/plan.md`, the paragraph of `--format json`: the built-in steps are listed under `builtins`, not under `tasks`, they have no project, command or edge, and a consumer that runs a plan must run both (one that reads `tasks` alone silently skips `codebase:check`).

**K4, step lines.** `Sources::workflow(workflow, Some(value))` searched the last text holding `value` for its first position, once per failing step: quadratic over thousands of failing steps, and a step written twice pointed twice at its first entry. It is split in two: `Sources::workflow(workflow)` for the line of the workflow's key, and `Sources::steps(workflow, steps)`, which reads the list of each text once (each value to its positions, in order) and gives the n-th occurrence of a value in the merged list the n-th occurrence in the last text whose list holds it that many times, else its last occurrence in the last text that holds it. `workflow_errors` computes it once per workflow with a step problem; `select_target` once per workflow, lazily, at its first failing step. Nothing else in the errors changed (same number, same text, no cap). `docs/plan.md` says it.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 a layer's `[workflows.check]` and the repository's task `check` | `-p codebase --test plan_cli`, `a_workflow_problem_of_the_merged_contract_is_a_contract_error`, case "layer workflow, repository task" (fixture `tests/fixtures/plan/workflow-layered`): `check`, `plan lint` and `run lint` exit 2 with ``error[CBK-0539]: workflow `check` has the name of a task`` then `--> rules/flow/rule.toml:8 (layer path:layer)`, the docs line, nothing on stdout | pass; failed before (31fc0e2: `codebase check` exit 0) |
| J1 the reverse | same test, case "layer task, repository workflow": origin `codebase.toml:8` | pass; failed before |
| J1 the line of a step in a layer | same test, case "layer step names a repository workflow": step 2 of the layer's `ci` names the repository's workflow `all`, origin `rules/flow/rule.toml:10 (layer path:layer)` | pass; failed before |
| J1 a valid merged contract unchanged | `a_valid_merged_contract_with_a_workflow_passes_check` (the layer's workflow `check`, the repository's task `verify`: `check` exit 0 with nothing on stderr, `plan check` gives `packages/a#lint`); every existing `check_cli`, `check_formats`, `plan_cli` and `run_*` test unchanged | pass (also before, as it should) |
| J2 K2 | `run_workflow`: `the_other_tasks_of_a_workflow_keep_the_strict_environment`, `--jobs 1` and `--jobs 4` | pass; fails under the mutation above |
| J2 K3 | `plan_cli`: `the_plan_json_tells_consumers_to_run_the_builtins_too` | pass; failed before (07c6847) |
| J2 K4 duplicated step | `-p codebase-plan --test workflow`: `a_duplicated_failing_step_points_at_its_own_line` (two CBK-0522, lines 32 and 33), `a_duplicated_step_of_the_merged_contract_points_at_its_own_line` (two CBK-0539 through `codebase_plan::workflow_errors`, lines 5 and 6 of the layer; a valid merge gives none) | pass; failed before (07c6847: lines `[32, 32]`, and line 5 twice in the layer) |
| J2 K4 10 000 steps | `ten_thousand_failing_steps_finish_quickly_each_at_its_line`: 10 000 distinct steps that select nothing (planned) and 10 000 repeated steps that name a workflow (merged), 10 000 errors each, each at its own consecutive line, under 60 s | pass (the whole `codebase-plan` suite in 0.4 s); failed before on the lines (9 999 of 10 000 at line 5). The time bound alone would not have failed before: about 1.2 s in a debug build |
| J3 nothing else changed | `cargo nextest run --workspace --locked` 1160 passed, 9 skipped; `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check` on this repository: clean | pass locally; CI on the three systems: see below |

"Failed before" was run at each tests commit, whose code is the code before the milestone (J1 tests at 31fc0e2, J2 tests at 07c6847).

## Tests fixed after their commit

None after a tests commit was pushed. Before anything was pushed, the J1 tests commit was amended once for a clippy `type_complexity` lint (a `Case` type alias for the table of cases); no assertion changed.

## Choices where the contract left room

- Where the check lives: in `load_contract_with_fragments`, the loader `check` already shares with `commit-msg`, `plan` and `run`, rather than in `check::run` alone, so that the four commands give the same answer (exit 2) and none passes a contract another refuses as invalid.
- The rendering: the plan's `Error::render`, as K1 asks ("naming the text and line of the workflow or step as `plan` does"), not the contract's `Diagnostic` snippet, which knows one text only and cannot point inside a layer.
- The cost on a valid contract: the texts are parsed and indexed only when there is a problem to place.
- K4's rule for a value written several times in several texts (the n-th occurrence, then the last): the merge keeps a step repeated inside one text and drops one repeated across texts, and this rule gives each kept occurrence its own entry in both cases.
- K2 on Windows: the negative half only (NB-0053); observing the canary inside `codebase check` portably would need a test hook in `codebase check` itself.

## What I could not do, and findings

The tool commands (`tool add`, `tool check`, `setup`, `exec`) load the merged contract through `tool_common::load_contract`, outside the touches, and still do not refuse a merged workflow problem. This and the rest are in NB-0053.

## CI

CI (`.github/workflows/ci.yml`) runs on `pull_request` and on pushes to `main` only. This branch has no pull request (the orchestrator opens it), so no CI run exists for it yet and the three systems are not checked. The mission stays `running` until CI is green on Linux, macOS and Windows; then its status is `review`.
