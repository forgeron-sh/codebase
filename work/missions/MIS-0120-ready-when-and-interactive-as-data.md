+++
id = "MIS-0120"
title = "A task can declare `ready_when` as a table and `interactive`, the plan checks them, and the docs say the cache is on by default"
initiative = "INI-0017"
status = "done"
depends_on = []
decided = ["DEC-0080", "DEC-0063", "DEC-0066", "DEC-0039", "DEC-0065"]
touches = ["crates/codebase-contract/", "crates/codebase-plan/", "crates/codebase-model/", "crates/codebase/src/cache/key_vs_affected.rs", "crates/codebase/tests/plan_cli.rs", "schema/codebase-1.json", "schema/codebase-plan-1.json", "tests/fixtures/plan/", "tests/fixtures/contract/", "tests/expect/plan/", "docs/plan.md", "docs/run.md", "docs/cache.md", "work/initiatives/INI-0017-long-running-tasks.md", "work/notebook/", "work/runs/MIS-0120/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`ready_when` is a table (`port`, `log`, `http`, `timeout`) and `interactive` a boolean, both on a task, read, validated, merged by the layers like the other task fields, carried by the plan and its JSON, and checked: a bad value, a `ready_when` on a task that is not persistent, a task that needs a persistent task with no `ready_when`, `retries` or `timeout` on a persistent task, and an interactive task that needs a persistent one are errors with a code. Nothing runs differently yet. The docs that say the cache is off unless asked for say it is on by default.

## Why

DEC-0080 makes long-running tasks a feature. The data comes first so that the scheduler (MIS-0121) and `run` (MIS-0122, MIS-0123) read a settled shape; it needs no process.

## Constraints

- Contract (`crates/codebase-contract/src/schema.rs`): `ready_when` becomes `Option<ReadyWhen>` with `port` (1 to 65535), `log` (non-empty text), `http` (a string, validated: starts with `http://`, has a host, no userinfo), `timeout` (a duration as `timeout` is read, default `60s` when absent, at most `1h`), `deny_unknown_fields`; at least one of `port`, `log`, `http`. `interactive: Option<bool>`. The string form of `ready_when` is now a parse error that names the table form (an error of the same family as the other invalid values of a task).
- Layers: `ready_when` is replaced as a whole by the later table (as `resources`), `interactive` is a scalar override. `provenance` of the plan names both fields like the others.
- Plan (`codebase-plan`): `Task` carries `ready_when` as the table and `interactive`; the plan JSON (`codebase-plan/1`) shows them; a field a contract does not state is absent (no default filled in, as today).
- Plan checks, found for every task of the plan that is built (not only the selected ones, as the other plan checks), each with a `CBK` code in the range CBK-0660 to CBK-0669 reserved here, described once in `docs/plan.md` with what, why and fix (DEC-0039): (a) `ready_when` on a task that is not `persistent = true`; (b) `ready_when` with none of `port`, `log`, `http`, or a value out of range (the contract crate reports the shape, the plan the cross-task rules; the coder decides where each lives and says so in the report); (c) a task whose `needs` holds a persistent task with no `ready_when`; (d) `persistent = true` with `retries` or `timeout`; (e) `interactive = true` on a task whose `needs`, direct or not, holds a persistent task. A `needs` that crosses a `^` or a selector is checked after it is resolved.
- `crates/codebase/src/cache/key_vs_affected.rs` builds a `Task` by hand: only the changes the new type forces. The cache keys of every existing task do not change (the cache goldens stay byte for byte): `interactive` and the table form of `ready_when` are not hashed here; a persistent or interactive task is never cached (MIS-0122, MIS-0123).
- Docs: `docs/run.md` line 3 and `docs/plan.md` ("Limits") say the cache is on by default (DEC-0066) and that `--no-cache` or `[cache] enabled = false` turn it off; the "What is carried" table of `docs/run.md` and the CBK-0528 line stay until MIS-0122, but the table rows for `persistent` and `ready_when` say that the fields are read and checked, and that `run` refuses them until MIS-0122 lands. `docs/plan.md` documents the two fields and the new codes.
- No new dependency. Library rules of `AGENTS.md`.

## Out of scope

Running anything, the scheduler, probes, the `restart_on_change` field, the run JSON, the cache key, `codebase.lock`, `examples/`.

## Context

DEC-0080, DEC-0063, DEC-0066; `design/06` section 13; `docs/plan.md`; `crates/codebase-contract/src/{schema,validate,merge}.rs` and `tests/{parse,merge,json_schema}.rs`; `crates/codebase-plan/src/{resolve,graph,checks,codes,types}.rs`; how `resources` is merged and validated today (the model to follow); the fixtures `tests/fixtures/contract/valid/all-sections.toml` and `tests/fixtures/plan/resolve/codebase.toml`, which use the string form of `ready_when` and are moved to the table form; `tests/expect/plan/resolve-overrides.json`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| R1 | the contract reads and validates `ready_when` and `interactive` | `cargo nextest run -p codebase-contract --test parse --test merge --test json_schema`: valid tables (each probe alone, all three, a timeout), invalid ones (no probe, port 0 and 65536, empty log, `https://`, a URL with userinfo, a timeout over `1h`, an unknown key, the old string form), a later layer replaces the table, `schema/codebase-1.json` in step |
| R2 | the plan carries both fields | `cargo nextest run -p codebase-plan --test resolve`: `ready_when` and `interactive` in the resolved task and their provenance; `tests/expect/plan/resolve-overrides.json` and `schema/codebase-plan-1.json` updated; every existing plan golden unchanged |
| R3 | the plan checks of the Constraints | `cargo nextest run -p codebase-plan --test graph` and `cargo nextest run -p codebase --test plan_cli`: each of (a) to (e) has a failing and a passing case, the message names the task and the fix, exit codes as the other plan errors, `docs/plan.md` describes each code once (a test that every code is documented, as for the other plan codes) |
| R4 | the docs are true | `docs/run.md` and `docs/plan.md` no longer say that the cache is off unless asked for (`grep -n "off unless" docs/run.md docs/plan.md` prints nothing), the two fields are documented; `cargo nextest run -p codebase --test cache_run` still passes (no cache key changed) |

## Stop when

- A cache golden or key of a task that does not use the new fields changes: record which, stop.
- `ready_when` as a table cannot be merged by the layers like `resources` without a change to DEC-0015 or DEC-0016: record what is missing, stop.
- The range CBK-0660 to CBK-0669 is taken on `main` when the coder starts: choose the next free range, record it in the Log (not a reason to stop).

## Log
- 2026-12-05, coder: R1 to R4 done on branch `mis-0120` (no push, the orchestrator merges). Codes CBK-0660 to CBK-0664 (range free on `main`). `[tasks.<name>]` of two texts is merged by key as `resources` is (DEC-0016); a project override replaces `ready_when` whole. DEC-0080 point 6 (one interactive task per run) left for MIS-0123. Report in `work/runs/MIS-0120/report.md`. Status `review`.
- 2026-12-05, orchestrator: CBK-0660 to CBK-0669 were taken on `main` by MIS-0098 (engines) while this mission ran; the plan checks are CBK-0680 to CBK-0684. Review: valid (`work/runs/MIS-0120/review.md`). Status `done`.
