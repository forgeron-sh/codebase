+++
id = "MIS-0025"
title = "The task plan: resolved tasks, the graph of a target, cycles with their provenance, `codebase plan`"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0024"]
decided = ["DEC-0006", "DEC-0008", "DEC-0039"]
touches = ["crates/codebase-plan/", "crates/codebase/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/", "design/11-architecture-and-codebase.md", "schema/", "tests/fixtures/plan/", "tests/expect/plan/", "docs/plan.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

From the contract and the projects that Codebase already knows (`codebase-model`), a new pure crate, `codebase-plan`, computes the resolved task of every project (`design/06` §2), the graph that a target needs (`design/06` §3), and refuses a cycle by showing it. `codebase plan <target>...` prints the result. Nothing is run (MIS-0026), nothing is hashed, no cache.

## Why

`codebase run` (MIS-0026) must start from a plan that has already been checked: a task that does not exist, a `needs` that points nowhere, a cycle. Doing this first, with no process involved, makes it testable with golden files on the three systems and gives the contract's `[tasks]` section (parsed and validated since INI-0001, "not acted on yet") its first meaning.

## Constraints

- A new crate `crates/codebase-plan`, pure: no I/O, no process, no clock. It depends on `codebase-contract` (the types), `codebase-model` (projects and project edges) and `codebase-rules` (the selector language) as the workspace already orders them (`design/11` §2; add one line for the new crate). If using `codebase-rules`' selector from a new crate needs that selector to be made public or moved, do the smallest change and say so in the Log; if it needs more than that, stop and ask.
- Resolved task, the fields of `design/06` §2 that the contract already has: id (`project`, `name`), command (`run` kept as the text given, or `script`; the text is not parsed and `{{ ... }}` is not evaluated in this mission), `cwd` (the project directory), `inputs`, `outputs`, `needs` (resolved to task ids), `env` (the task's additions over `[env]`), `timeout`, `retries`, `network`, `protected`, `resources`, `persistent`, `ready_when`, `cache`, and, for each field, its provenance (the contract file or layer, and the line, as the contract diagnostics already give them). No toolchain identity here.
- Which projects get a task: a task of `[tasks.<name>]` with a `for` selector is instantiated for every project the selector matches (`kind:`, `lang:`, `tag:`, `path:`, `&`, `|`, `!`, the rules' selector); a `[tasks.<name>]` without `for` is instantiated for no project (it can only be reached through a `[project."x".tasks.<name>]` of its own, which then stands alone). `[project."x".tasks.<name>]` overrides the inherited task of that project field by field: the scalars (`run`, `script`, `timeout`, `retries`, `network`, `persistent`, `ready_when`, `cache`) are replaced; setting `run` clears an inherited `script` and the reverse; `inputs` is concatenated after the inherited ones unless its first element is `"!replace"`, which drops the inherited ones (and the marker itself); the other lists (`outputs`, `needs`, `protected`) and the tables (`env`, `resources`) replace what they override as a whole (the most conservative reading of `design/06` §2, which gives a merge rule for `inputs` only; confirmed by the owner when the mission is closed). A `[project."x".tasks.<name>]` for a project the selector did not match defines a task for that project alone. A `[project."x"]` key is a project name or a glob of project names, as the contract already says.
- `needs` entries: `name` (a task of the same project; absent is an error naming the project, the task and the line), `project#name` (a task of another project; an unknown project or task is an error), `selector#name` (every matching project that has the task; a selector that matches nothing is an error, one that matches projects where the task is absent skips them), and `^name` (the task `name` of each direct dependency project of this project, by the project edges of `codebase-model`: manifests and `depends_on`; a dependency project without that task is skipped, no error). `^` is one level; the transitive closure is obtained because each of those tasks has its own `needs`. A task that needs itself, or a loop through any of these, is a cycle.
- Targets: `name` (every project that has the task), `project#name`, `selector#name`, as for `needs`. `--affected` and workflows are not part of this mission. A target that selects nothing is an error that says so and lists the task names that exist.
- The graph of targets: the closure over `needs` (including the `^` expansion), duplicates merged, in a stable topological order (ties broken by project then task name, so the output is the same on the three systems); a cycle is refused with the path of the cycle, one line per task with its provenance, and the code of the cycle error; every other error is reported together (the diagnostics are collected, not first-only, as in MIS-0018).
- `codebase plan <target>... [--format text|json]` in `crates/codebase`, following the style, exit codes (0 ok, 2 invalid contract, 1 a plan error such as a cycle or an unknown task) and `--format` of the existing commands; it reads the repository as `codebase check` does and writes nothing. The JSON is `codebase-plan/1` (documented in `docs/plan.md` and given a JSON Schema in `schema/codebase-plan-1.json`, kept in step by a test as the other schemas are): the targets, the tasks of the closure in order with their fields and provenance, and the edges. `--format text` is one line per task in order with its `needs`.
- Error codes from the first free `CBK-` number (grep the crates and `docs/*.md`; the highest so far is CBK-0516, MIS-0024 may add some), each described once in `docs/plan.md`, messages by DEC-0039.
- Rust rules of `AGENTS.md`, no new third-party dependency (a new crate of this workspace is not one); if `deny.toml` needs the crate in a `wrappers` list so the binary alone may use it, add that and a matching case in `xtask/src/selftest.rs`, as MIS-0021 did.
- CI portability lessons of the previous missions: no shared test helper unused on a platform (`dead_code` under `-D warnings`), imports used by `#[cfg(unix)]` tests inside those tests, short temp paths, no `#!/bin/sh`, goldens with LF only and no absolute path.

## Spikes

None.

## Out of scope

Running anything, hashing, inputs and outputs globs (only carried as text), `^:outputs` in `inputs` and `@file:` sets, `--affected`, workflows and matrices, evaluation of `{{ ... }}` templates, `persistent` and `ready_when` semantics beyond being carried, the toolchain identity of a task, the cache key.

## Context

`design/06` §2, §3, §11; `design/02` §3.8; `crates/codebase-contract/src/schema.rs` (`Task`, `Env`, `Resources`, `Project`) and `validate.rs` (`tasks`); `crates/codebase-model` (assembly of projects and edges) and `crates/codebase-rules/src/selector.rs`; DEC-0006, DEC-0008, DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the resolved tasks are the expected ones | `cargo nextest run -p codebase-plan --test resolve`: on fixture repositories (`tests/fixtures/plan/*`) a task is instantiated for the projects its `for` matches and for no other, a project override replaces scalars, clears `script` when `run` is set, concatenates `inputs` and drops the inherited ones with `"!replace"`, replaces the other lists as a whole; each resolved task equals the golden `tests/expect/plan/resolve-*.json` byte for byte, with provenance |
| J2 | the graph and its refusals | `cargo nextest run -p codebase-plan --test graph`: the closure of a target over `name`, `project#name`, `selector#name` and `^name` needs, in the stable order of the golden; a cycle of two tasks, a cycle through `^`, and a self-need are refused with the path and provenance of the golden; an unknown project, an unknown task, a selector that matches nothing and a target that selects nothing each give their code; two problems in one contract are both reported |
| J3 | the command and its schema | `cargo nextest run -p codebase --test plan_cli`: `codebase plan test` and `--format json` on the fixture give the expected text and JSON (`tests/expect/plan/*.txt`, `*.json`), exit codes as stated, nothing written; the JSON validates against `schema/codebase-plan-1.json`, which equals the generated one; every code of the crate appears once in `docs/plan.md`; the full `cargo nextest run --workspace --locked`, clippy, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

The tasks that a layer contributes are not in the merged contract that `codebase check` reads (the plan would silently ignore them): record it and ask. The project edges that `^` needs are not available from `codebase-model` without changing its public model beyond adding a field or a method. The selector of `codebase-rules` cannot be reached from a new crate without moving it.

## Log
- 2026-11-28, coder (Opus), `claude/mis-0025-task-plan`: J1 to J3 tests first then code (c7c82c2 with a stub, a2bab7b, c0076e3, 080ddc1, e21ca8a, e44c06e). New pure crate `codebase-plan` (resolved tasks, closure over `needs` and `^`, cycles with provenance, targets), `codebase plan <target>... [--format text|json]`, JSON `codebase-plan/1` with `schema/codebase-plan-1.json`, codes CBK-0517 to CBK-0526 in `docs/plan.md`. No Stop-when clause triggered: layer tasks come in through `rules/*/rule.toml` fragments merged as `check` merges them, `Workspace.edges` provides the `^` edges, `codebase_rules::Selector` was already public. fmt, clippy, nextest (953 passed, 9 skipped), deny, lint-selftest and `xtask shop --check` pass on Linux. Not run: macOS, Windows. No file outside `touches`.
- Where the contract left room, the coder chose (confirmed by the orchestrator, most conservative): `codebase-plan` depends on `codebase-model` and `codebase-rules`, not on `codebase-contract`; `deny.toml` gets a binary-only ban on `codebase-plan` and the crate in the wrapper list of `codebase-ecosystems` (deny counts dev-dependencies, the plan's tests build the model from npm fixtures); provenance: a scalar shows the last place that set it, lists show every place that added to them, plus `defined`; the resolved task carries only what the contract states (no defaults); extra codes CBK-0523 (no or both of `run` and `script` after the layer merge), 0524 (an override key matching no project), 0525 (two override keys hitting one task), 0526 (`for` inside a project task); `selector#name` with matching projects none of which has the task is an error, `^name` that expands to nothing is not; every `needs` and every cycle of the repository is checked, not only those of the closure; a target `project#name` with a missing task is CBK-0522; text format `id  needs a, b`; the clock is needed as for `check`. The contract's rule that `[project."x".tasks.y]` replaces `outputs`, `needs`, `protected`, `env` and `resources` as a whole, with a merge rule for `inputs` only, is confirmed.
- 2026-11-28, reviewer (fresh, Opus, light lane, `work/runs/MIS-0025/review.md`): not valid, one blocking finding. B1: when a layer and the repository wrote the same `[project."x".tasks.y]` table, the layer's `script` silently replaced the repository's own `run` (the repository is merged last and must win), reproduced with a three-package repository and `codebase plan t --format json`. Everything else held: J1 to J3 replayed on the commits before the code, determinism (byte-identical JSON across `env -i`, other HOME and TMPDIR, locale C and tr_TR), no stack overflow in the plan's own closure, BFS, topological order and JSON writer, nothing written by the command, outputs validate against the committed schema.
- 2026-11-28, coder, fix round 1 (e778d55 tests, 9bc3a2a code, 959 passed): in an override table the last stating text wins and clears the other of `run` and `script`, in both directions and for a stand-alone override (found while writing the tests); CBK-0523 keeps its meaning for the task table; control characters of task ids, `needs` entries and targets are escaped in every text rendering; each source text is parsed once and indexed by line, a map for projects and aliases and an adjacency map for `^`: a chain of 10 000 tasks went from 7.58 s to 0.44 s, 5 000 projects from 24.2 s to 10.9 s (the rest is in `codebase-contract` and `codebase-model`, outside touches), 50 000 tasks 13.0 s of which about 11.9 s is `check --contract`. Not re-reviewed by a fresh session: the three tests that fail before the fix.
- Notebook: NB-0035, NB-0036 and NB-0037.

