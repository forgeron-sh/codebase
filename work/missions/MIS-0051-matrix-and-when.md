+++
id = "MIS-0051"
title = "`matrix` and `when`: step instances over projects, platforms and values, and CEL conditions, expanded and evaluated at plan time"
initiative = "INI-0012"
status = "done"
depends_on = ["MIS-0050"]
decided = ["DEC-0058", "DEC-0057", "DEC-0056", "DEC-0049", "DEC-0046", "DEC-0039", "DEC-0035"]
touches = ["crates/codebase-contract/", "schema/codebase-1.json", "crates/codebase-rules/src/", "crates/codebase-rules/tests/", "crates/codebase-plan/", "schema/codebase-plan-1.json", "crates/codebase-run/", "schema/codebase-run-1.json", "crates/codebase-vcs/src/", "crates/codebase-vcs/tests/", "crates/codebase/src/main.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/run/", "crates/codebase/src/check.rs", "crates/codebase/src/exec.rs", "crates/codebase/src/affected.rs", "crates/codebase/src/workspace.rs", "crates/codebase/tests/", "tests/fixtures/contract/", "tests/fixtures/plan/", "tests/fixtures/run/", "tests/expect/plan/", "tests/expect/run/", "docs/plan.md", "docs/run.md", "docs/exec.md", "docs/cli.md", "design/11-architecture-and-codebase.md", "xtask/", "examples/", "Cargo.lock", "work/notebook/", "work/runs/MIS-0051/"]
risk = "T2"
needs_owner = []
+++

## Objective

A step may carry a `matrix` and a `when` (DEC-0058). `matrix` expands it into instances: one per project a selector matches (`project`), one per platform id (`platform`, the other platforms' instances skipped on this machine), and one per combination of literal values of named axes, whose tasks run as task instances with `CODEBASE_MATRIX_<AXIS>` set. `when` is a CEL expression over `env` (declared names only), `ci`, `git`, `platform`, `workflow`, `matrix` and `affected`, evaluated by `codebase-plan` for each instance before any task starts; a false `when` skips the instance and lets its dependants and gates go on. `codebase plan` shows each instance, its values, its `when` and the result; `codebase run` runs what is left with every rule of MIS-0050.

## Why

INI-0012's second exit criterion: one check per project, a platform instance per job of a CI matrix from one definition, and "only when affected" (DEC-0058). The task instances made here are what INI-0004's key identifies (DEC-0056), so they are built before the cache. T2: `when` reads the environment (strict-environment rules apply to what an expression may see), and task instances add variables to a task's environment.

## Constraints

### M1. The contract

- A table step gains `matrix` (a table of at most 4 axes) and `when` (a string). The rules of DEC-0058 1 to 6 that need no workspace are contract problems found by the shared loader and `codebase check` (exit 2), each with its own code, continuing from the last code MIS-0050 used up to CBK-0579: an axis name that is not valid; more than 4 axes; an axis with no value, a duplicate value, a value that is not valid; `project` that is not a selector string; an unknown platform id; a matrix on a gate; a `when` that does not parse as CEL (with its position); a `when` that reads a name of `env` not declared in `pass` or `hashed` of the merged contract's `[env]` (the static walk of DEC-0058 8), or indexes `env` with anything but a literal string. If the codes up to CBK-0579 do not suffice, stop and ask (CBK-0580 to CBK-0599 are observe's).
- `schema/codebase-1.json` is regenerated.

### M2. Expansion, in `codebase-plan`

- After the steps of MIS-0050 are planned, each step with a `matrix` becomes its instances, in axis-name order then value order: `project` instances in the order of the plan's projects, values in the order written. An instance id is `<step id> (<value>, ...)`. `needs` on a matrix step waits for every instance; a gate needing it passes when every instance counts as passed.
- `project`: one instance per project the selector matches in which the step's targets select at least one task; its targets are restricted to that project. A selector that leaves no instance is a plan error with its code (exit 1).
- `platform`: the instance for the run's platform (`--platform`, else the machine's: the existing detection of `codebase exec`) is planned; every other instance is kept as a node with the reason `platform` and no task.
- Other axes: each task the instance's targets select becomes a task instance `<project>#<task>[<axis>=<value>,...]` with every field of the resolved task, plus its matrix values (a new field of the resolved task, absent for every task that is no instance, so that existing goldens do not change). Tasks a task instance needs through task `needs` are not multiplied. Two instances of one task are two tasks of the plan, ordered by the plan's usual rule then by their values.
- The product of the axes over 256 for one step is a plan error with its code, given before any expansion is materialised (a contract with a 10-axis or a 10,000-value matrix must fail in time of the order of its text, J2).

### M3. `when`, through the CEL host of `codebase-rules`

- A new, separate API of the host (`when` API 1, DEC-0058 8): `env`, `ci`, `git` (`branch`, `sha`), `platform` (`id`, `os`, `arch`), `workflow`, `matrix`, `affected`. Nothing of the rule API (`project`, `ws.*`) is bound: an expression that names one fails to evaluate, with its code. The budget and deadline of DEC-0049 apply; exceeding either is an error with its code, never a hang or a crash.
- `codebase-plan` evaluates it once per instance, after expansion, with values the binary passes in (a value type of `codebase-plan`; no I/O in either crate). `affected` is true without `--affected`, else whether the instance selects at least one affected task.
- The binary gathers the values: `env` from its own environment, only the names declared in `pass` or `hashed` of `[env]` (the same reading as the run's strict environment: one function, not a copy); `ci` from `CI`; `git.branch` and `git.sha` by two `git rev-parse` calls in `codebase-vcs` (DEC-0046), with `-z` or the equivalent where a name is printed, a detached `HEAD` giving an empty branch; `platform` from `--platform` or the machine.
- A result that is not a bool, or an evaluation error, stops the plan with its code and the step, exit 2 (a problem of the contract's expression), before any task starts.
- A false `when` makes the instance `skipped` with the reason `when`; its tasks are not planned unless another step, another instance or a task `needs` brings them. Its dependants and gates treat it as passed (DEC-0057 6).

### M4. The environment of a task instance

- A task instance's environment is the task's strict environment plus `CODEBASE_MATRIX_<AXIS>=<value>` for each of its axes, set after every other source so that no `pass` name, file or `run` word can change them. A `CODEBASE_MATRIX_*` variable of Codebase's own environment never reaches any task (the allowlist's `CODEBASE_*` rule excludes that prefix), instance or not: `docs/exec.md` and `docs/run.md` say so. `codebase exec --strict` keeps its own behaviour except for that exclusion, which it shares (one list, as MIS-0030 made it).

### M5. Plan and run output

- `codebase plan` gains `--platform <id>` (the ids `codebase run` takes; an unknown id is a usage error, exit 2). The plan's `steps` gain, per instance, `matrix` (axis to value), `when` (the expression), `when_value` (true or false) and `when_inputs` (the names of `env` it read, never a value, and the `git`, `platform`, `ci`, `affected` values it used), and `reason` `platform` or `when` for a skipped instance; tasks that are instances gain `matrix`. The text form names each instance and, for a skipped one, why. All optional and absent without `matrix` and `when`: MIS-0050's goldens are unchanged.
- `codebase run` reports the skip reasons `when` and `platform` in `codebase-run/1`'s `steps`; the per-task summary lines of task instances use their instance ids. Schemas regenerated.

### M6. Common

The constraints G4 and G5 of MIS-0050 apply unchanged (byte-identical goldens for workflows without the new keys, `AGENTS.md`, no new dependency, CI portability lessons, targeted commands then the full gate).

## Spikes

None: CEL is pinned and measured (DEC-0049); the git reads are of the age of those DEC-0046 measured.

## Out of scope

`include` and `exclude` in a matrix, values from a file, a `when` that reads the outcome of another step, `when` on a task (only steps), `matrix` on tasks outside workflows, the check report (MIS-0052), the layers (MIS-0053), the key and the cache (INI-0004: the matrix values are carried in the resolved task, nothing hashes them here).

## Context

DEC-0058 (the whole of it), DEC-0057, DEC-0049 (the budget and the engine), DEC-0046, DEC-0035 (the platform ids and tiers); `design/06` §14; `design/05` (platform ids); `docs/plan.md`, `docs/run.md`, `docs/exec.md` (the allowlist, the shared list of MIS-0030); MIS-0050 (its Log and review); `crates/codebase-rules/src/expr.rs` (the host, `EXPR_API`, the budget), `selector.rs`; `crates/codebase-plan/src/`; `crates/codebase-vcs/src/lib.rs`; `crates/codebase/src/exec.rs` (the allowlist and the platform detection), `run/prepare.rs`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the contract reads `matrix` and `when` and refuses the rest | `cargo nextest run -p codebase-contract -p codebase-rules` and `-p codebase --test contract_cli`: each problem of M1 gives its own code, its line (and for `when` its position) and exit 2 from `codebase check` and the shared loader; `env.UNDECLARED`, `env["UNDECLARED"]` and `env[x]` are refused without running anything, `env.DECLARED` (in `pass` or `hashed`, of `[env]` or of a layer's `[env]` merged) is accepted; the schema equals the generated one; every new code appears once in `docs/plan.md`. |
| J2 | expansion | `cargo nextest run -p codebase-plan` and `-p codebase --test plan_cli`: fixtures `tests/fixtures/plan/matrix-*` give `tests/expect/plan/matrix-*.{json,txt}` byte for byte for: a `project` axis over `kind:crate` (one instance per crate, targets restricted); a `platform` axis with `--platform linux-x64-gnu` and with `--platform darwin-arm64` (the planned instance changes, the others are `platform` skips); a literal axis of two values combined with `project` (task instances with ids and `matrix`, a shared needed task planned once); `needs` on a matrix step and a gate over it; a product of 257 (error, exit 1, its code) and a contract with 4 axes of 64 values each that fails in under 1 s in a release build; MIS-0050's goldens unchanged. |
| J3 | `when` evaluates what DEC-0058 binds, and only that | `cargo nextest run -p codebase-rules --test when` and `-p codebase-plan`: a table of expressions and values over every binding (including `has(env.X)` for a declared unset name, a detached `HEAD`, `affected` with and without `--affected`, `matrix.target` in an instance), each with its expected bool; a non-bool result, a runtime error, `project.path` or `ws.files` (not bound), nested comprehensions over literal lists whose product exceeds 200,000 iterations (the budget) each give their code with nothing run; a property test over at least 500 generated environments from fixed seeds: a variable set in Codebase's environment and not declared is never visible to an expression (an expression trying each of the generated names by `has(env.<name>)` is false for every undeclared one). |
| J4 | runs with instances, skips and the matrix environment | `cargo nextest run -p codebase --test run_matrix` (new): a workflow with a literal axis runs each task instance once, and each sees `CODEBASE_MATRIX_TARGET` with its value and no other `CODEBASE_MATRIX_*` (a canary `CODEBASE_MATRIX_EVIL` set in the parent is absent from every task, instance or not); a step with `when = "git.branch == 'nope'"` is `skipped`/`when` in `--json`, its dependant step runs and the gate passes; `when = "affected"` under `--affected --base` skips the unaffected step; a `platform` instance for another platform is `skipped`/`platform`; a task instance that fails fails the run with exit 1 and the gate is `failure`; `codebase exec --strict` passes no `CODEBASE_MATRIX_*` either (`exec` test extended); the run JSON validates against the regenerated schema; on the three systems in CI. |
| J5 | documented, nothing else changed | `docs/plan.md` (matrix, instances, ids, `when` and its API, `--platform`, the codes, the limits), `docs/run.md` (instances, skips, the matrix environment), `docs/exec.md` (the `CODEBASE_MATRIX_*` exclusion), `docs/cli.md`; the "not supported" sentences of MIS-0050 removed; the full gate of MIS-0050 J5 clean, `examples/` unchanged. |

## Stop when

- A rule of DEC-0058 cannot be built without I/O in `codebase-plan` or `codebase-rules`, or without a second CEL engine or a new dependency.
- The `CODEBASE_*` allowlist rule cannot exclude `CODEBASE_MATRIX_*` without changing what `exec --strict` passes otherwise.
- An existing golden of MIS-0050 or before must change for a contract without `matrix` and `when`.
- The codes up to CBK-0579 are not enough.

## Questions this contract leaves to the coder's reading of the code

Answer each in the Log, choosing the most conservative reading that works cleanly:

1. How the `when` API shares the CEL host of `expr.rs` (budget, deadline, error positions) without binding any of the rule API.
2. Whether `git.branch` needs `git symbolic-ref --short -q HEAD` or `git rev-parse --abbrev-ref HEAD`, and what each gives on a detached `HEAD` and a branch whose name holds `/`.
3. Where the platform of the run is detected today, so that `plan --platform` and `run --platform` use one function.
4. How a task instance appears in `--affected`'s reasons (the reasons of its task, unchanged).

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0058); `blocked` on `depends_on` (MIS-0050).
- 2026-12-04, coder: done, status `review`. Commits on the worktree branch: J1 and J3 (contract, rules), J2 (plan, vcs, run types, binary), J4 and J5 (run_matrix, exec test, docs). The harness refused `work/runs/MIS-0051/report.md`: the full report is in the hand-back.
  - Answers. (1) `when` shares the CEL host of `expr.rs` through its parse (`expr::compile`), its error text and positions (`describe`, `position`, `offset_of`) and its tree walk (`children`), and the iteration budget `MAX_ITERATIONS`; it builds its own `Env` and `Context` with the seven names of API 1 and its own wall-clock `Interrupt` (2 s), and never uses `Engine`, which binds the rule API. A name outside the API is refused before evaluation, even where evaluation would not reach it. (2) `git symbolic-ref -q HEAD` with `refs/heads/` stripped: it gives the whole branch name (`feature/a/b`), and exits 1 with no message on a detached `HEAD`, which is the empty branch; `rev-parse --abbrev-ref HEAD` prints `HEAD` on a detached one, which cannot be told from a branch, and needs two calls for a repository with no commit. `head_sha` is `rev-parse --verify -q HEAD^{commit}`, empty before the first commit. Both in `codebase-vcs`, with `crates/codebase-vcs/tests/head.rs`. (3) `platform_or_fail` in `crates/codebase/src/exec.rs`: `plan::when_values` and `run` both call it with the `--platform` they were given; a plan without `matrix` and `when` does not call it, so it needs neither platform nor `git`. (4) A task instance has the reasons of the task it is an instance of (`affected::` looks up `<project>#<task>`), unchanged; an instance is affected for its `when` when a task it selects is.
  - Decisions where the contract left room. `matrix` and `when` are checked per text (CBK-0573 to CBK-0578, found by `check --contract` in a text with `extends`) except the names of `env` (CBK-0579), which are checked in the merged contract only, since a layer may declare them (`parse_with` takes the extra checks of the plan crate). A declared name of `env` that is not set is absent, so `env.NAME` alone is CBK-0362 and `has(env.NAME)` is false (DEC-0058). `Error::is_contract` makes the binary exit 2 for CBK-0362 to CBK-0364 and CBK-0573 to CBK-0579, 1 for CBK-0705 and CBK-0706. The step id of an instance is `<id> (<v1>, <v2>)` with the values in axis-name order; a skip at plan time is carried by `codebase_run::Step::skip` and never waits for the steps it needs. `CODEBASE_MATRIX_*` is also dropped from `pass` and from files, not only from `--strict`, so no source but the matrix reaches a task. Codes CBK-0573 to CBK-0579, CBK-0362 to CBK-0364, CBK-0705, CBK-0706 were enough.
  - Tests fixed after their commit: `matrix_and_when_are_unknown_keys_until_mis_0051` of `crates/codebase/tests/plan_steps.rs` is replaced by `plan_matrix.rs` (it asserted CBK-0102 for `matrix = "x"`, which is now a type error, CBK-0107, of the contract); the `allowed()` oracle of `crates/codebase/tests/exec.rs` now excludes `CODEBASE_MATRIX_*`. The API tests of the plan crate and the contract came in the same commit as the code, not before it. Guard: run on 4b91fac in a scratch worktree, 20 of the 33 tests of `plan_matrix`, `run_matrix` and `exec` fail (all but the two that say a workflow with no matrix or when is unchanged, and the exec tests that do not read `CODEBASE_MATRIX_*`); the tests of the contract, rules, plan and vcs crates need the new API and do not compile there. The 4 axes of 64 values fail in 0.04 s in a debug build (nothing is expanded before the product is checked).
- 2026-12-04 orchestrator: review round 1 not valid on one line (docs/run.md, the stale bullet on workflows in Limits). Fixed by the orchestrator under the owner's delegation (a one-line docs change inside `touches`) and checked against the review; no second round, the reviewer found everything else true. Leftovers in NB-0101. Status `done`.
