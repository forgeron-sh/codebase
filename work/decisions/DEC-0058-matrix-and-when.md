+++
id = "DEC-0058"
title = "`matrix` expands a step at plan time over projects, platforms and literal values; `when` is CEL evaluated by `codebase-plan` before any task starts"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0012", "INI-0004", "MIS-0051", "MIS-0052", "MIS-0054", "design/06"]
+++

## Context

`design/06` §14 gives workflow steps a `matrix` ("matrices expand into tasks with the matrix value hashed") and a `when` ("CEL over `{env (declared names only), git, platform}`"), and nothing more. The owner asked for a matrix per project and per platform, and for `when`, for example to run a step only when it is affected. CEL is already the language of level-2 rules (DEC-0010, DEC-0049: `cel` 0.16.0 in `codebase-rules`, with an iteration budget and a deadline). `codebase-plan` already depends on `codebase-rules` (for selectors) and does no I/O.

Three questions: what a matrix may range over, in which language `when` is written, and where and when it is evaluated.

## Options

Matrix:

a. No matrix: write one step per project or per value by hand.
b. Three kinds of axes, expanded at plan time: `project` (a selector), `platform` (platform ids), and named axes with literal values; no `include` or `exclude`.
c. GitHub Actions' matrix, with `include`, `exclude` and objects as values.

`when`, the language:

a. CEL, through the host of `codebase-rules`, with an API of its own.
b. A small own grammar (`affected`, `platform == "..."`, `&&`, `||`).
c. No `when`: `--affected` alone.

`when`, where and when:

a. At plan time, in `codebase-plan`, pure, from values the binary gathers, once per step instance, before any task starts.
b. At run time, in the binary, when the step becomes ready, so it could read the outcome of earlier steps.
c. In the CI only (GitHub `if:`), not in Codebase.

## Choice

Matrix b, `when` language a, `when` place a. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

### Matrix

1. `matrix` is a table of a step (DEC-0057) with at most 4 axes, each expanding the step into **instances**, the product of the axes, at most 256 instances per step (GitHub's own bound for a matrix). An axis name is 1 to 32 characters, lowercase ASCII letters, digits and `_`, starting with a letter.
2. **`project`**: a selector string, read as the selectors of `for` (`kind:crate`, `tag:ui`, `path:apps/*`...). One instance per project the selector matches **and** in which the step's targets select at least one task; the instance's targets are restricted to that project. Its value is the project's path.
3. **`platform`**: a list of platform ids, among the eight of `design/05` (`linux-x64-gnu`, `darwin-arm64`...). The instance whose value is the platform of the run (`--platform`, else the machine's) runs; every other instance is `skipped` with the reason `platform` (it counts as passed, DEC-0057). The same definition is thus run by each job of a CI matrix over systems, each job reporting its own instance.
4. **Any other axis**: a list of 1 to 64 distinct strings, each 1 to 64 characters of ASCII letters, digits, `.`, `_`, `-` and `/`. Each instance makes **task instances** of the tasks its targets select: id `<project>#<task>[<axis>=<value>,...]`, axes in name order, each run separately with the environment variable `CODEBASE_MATRIX_<AXIS>=<value>` (the axis name in upper case) set by Codebase in its strict environment. The value is part of the resolved task, so it is part of the task's key (DEC-0060). Tasks that a task instance needs through task `needs` are not multiplied: they are planned once, as today.
5. The id of an instance is `<step id> (<value>, <value>)`, the values in axis-name order, as GitHub names matrix jobs. `needs` names a step by its id and waits for **every** instance of it; a gate that needs a matrix step passes when every instance counts as passed.
6. A matrix on a gate, an axis with no value, a duplicate value, a `project` selector that matches nothing a target selects, an unknown platform id or a product over 256 are contract or plan errors with their codes, found before anything runs.

### `when`

7. `when` is a CEL expression (the engine of DEC-0049, through the host of `codebase-rules`) evaluated **in `codebase-plan`**, which stays free of I/O: the binary gathers the values and passes them in. It is evaluated once per step instance, after the matrix is expanded and before any task starts, by `codebase plan` and `codebase run` alike. It never sees the outcome of another step.
8. The API (`when` API 1) binds, and nothing else:
   - `env`: a map of the variables named in `pass` or `hashed` of the contract's `[env]` that are set in Codebase's environment. A reference to any other name (`env.SECRET`, `env["X"]`) is a contract error that `codebase check` finds without running anything; an index that is not a literal string (`env[name]`) is refused the same way. A declared name that is not set is absent (`has(env.NAME)` is false).
   - `ci`: a bool, true when `CI` is set and is neither empty nor `false` nor `0`.
   - `git`: `branch` (the short name of `HEAD`, empty when it is detached) and `sha` (the full id of `HEAD`), read by `codebase-vcs` (DEC-0046).
   - `platform`: `id`, `os` and `arch` of the run's platform.
   - `workflow`: the name of the workflow.
   - `matrix`: the values of the instance, by axis (empty when the step has no matrix).
   - `affected`: true without `--affected`; with it, true when the instance selects at least one affected task.
9. The result must be a bool. Anything else, an evaluation error, or the budget of DEC-0049 (200,000 comprehension iterations and a wall-clock deadline) exceeded, is an error with a code and the position in the expression, and nothing runs. No clock, no file, no network and no process are reachable from an expression.
10. A step whose `when` is false is `skipped` with the reason `when` (DEC-0057): its tasks are not planned unless another step or a `needs` brings them. A false `when` on a gate makes it `skipped` too.
11. `codebase plan` prints, for each instance, its `when`, the result and the values it read, so a skip can be explained; `codebase plan` gains `--platform <id>` so the platform values are those of the run being prepared.

## Consequences

- No new dependency: CEL is pinned already; the git reads are two `git rev-parse` calls in `codebase-vcs`.
- `CODEBASE_MATRIX_*` names are set by Codebase, never inherited: a variable of that name in Codebase's own environment does not reach a task (the allowlist's `CODEBASE_*` rule is narrowed for them).
- A matrix over projects makes one check line per project (DEC-0059), which is what a reader of a pull request sees on GitHub.
- Expansion happens before the key is computed: the cache (INI-0004) keys task instances, never steps.

## Revisit

When a repository needs `include` or `exclude`, a `when` that depends on the result of another step, or an axis whose values come from a file.
