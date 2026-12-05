+++
id = "MIS-0061"
title = "The task cache is on by default; `--no-cache` and the machine configuration turn it off, a repository can only turn it off; the corpus sees `mdx .#format` again"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0058"]
decided = ["DEC-0066", "DEC-0061", "DEC-0062", "DEC-0063", "DEC-0039", "DEC-0065"]
touches = ["crates/codebase/src/run/", "crates/codebase/src/main.rs", "crates/codebase/tests/", "crates/codebase-contract/src/", "crates/codebase-contract/tests/", "schema/codebase-1.json", "tests/fixtures/", "tests/expect/", "tests/corpus/mdx/overlay/", "docs/cache.md", "docs/corpus.md", "docs/run.md", "docs/ci.md", "docs/store.md", "docs/cli.md", "design/01-vision-scope.md", "design/06-engine.md", "design/12-roadmap.md", "work/initiatives/INI-0004-local-cache-behind-a-gate.md", "work/notebook/", "work/runs/MIS-0061/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

`codebase run` uses the local task cache unless someone turns it off (DEC-0066): the user for one run (`--no-cache`) or for the machine (`[cache] enabled = false` in `$CODEBASE_HOME/config.toml`), the repository for itself (`[cache] enabled = false` in `codebase.toml` or a layer) or for one task (`cache = false`). Before it, the differential corpus sees every task again: `mdx .#format` is no longer blind.

## Why

The owner decided on 2026-12-05 (DEC-0066, superseding DEC-0064): no eight-week soak; the cache is on by default as soon as the tests and the corpus are green. The last corpus run (dispatch 47515522880, on MIS-0058's branch) was green but did not count its week: `mdx .#format` was blind at all six commits (NB-0112 N2). Cause, read from the logs and the repository at `cdc3247`: in the overlay's step `check`, `format` (`prettier . --check`) runs at the same time as the package tests (`npm run test-api`), which write and then delete files that are not prettier-formatted inside the source tree (`packages/esbuild/test/esbuild.js`, `packages/mdx/test/context/fixture-<random>.js`, `packages/loader/test/webpack.cjs`, ...). Whether prettier sees one depends on timing, so its exit status differed between the two uncached runs at `start` and the task was excluded; the faster replay as the user `corpus` made the race visible. The repository's own CI runs format and tests one after the other.

## Constraints

### C1. The corpus (NB-0112 N2)

- The mdx overlay runs `format` in a step of its own that ends before the step running `test` starts (the workflow graph, DEC-0056), so no test writes into the tree while prettier reads it. Nothing else of the overlay changes; the harness, `corpus.yml` and the other repositories are not touched.
- A `corpus.yml` dispatch on the branch: green, no `blind` commit, `soak: week counted`.

### C2. On by default

- With no flag and no `[cache]` table (or a `[cache]` table without `enabled`), the cache is on. `--cache` stays (on for the run) and so does `--no-cache` (off for the run); both together stay a usage error.
- `[cache] enabled = false` in the machine configuration keeps it off for every run without `--cache`; `enabled = true` is accepted and changes nothing.
- A home that cannot be found or a store that cannot be used does not stop a run: the run goes on without the cache, as MIS-0055 does for a store it cannot use, and says so once on standard error.
- The line said when the cache is on no longer says `experimental`; it says how to turn it off. `--summarize` with the cache off says which of the ways turned it off.
- `--observe` still turns it off for the run (DEC-0063 5).

### C3. A repository turns it off, never on

- The contract gains a `[cache]` table with one key, `enabled`. `enabled = false` in `codebase.toml` or in a layer turns the cache off for every run of that repository, `--cache` included, and the run says once why. Merged as a scalar (`docs`: a later layer wins), but `enabled = true` anywhere is a contract error with a new code (CBK-0613), found by `codebase check` and the shared loader (exit 2): a repository cannot decide that a machine caches.
- The per-task `cache = false` is the way to turn it off for one task; it keeps its meaning and its reason in the run's JSON.
- `schema/codebase-1.json` regenerated.

### C4. Common

Rules of `AGENTS.md`; no new dependency; tests first. The existing tests that relied on the cache being off by default (two runs that expect a task to run twice, goldens of standard error) are fixed by setting what they rely on (`--no-cache` or a machine configuration), never by weakening what they check; each is named in the report.

## Out of scope

The remote cache (INI-0006), the stat cache (NB-0106), the other notes of NB-0112 (N1, N3 to N9), the release and install leftovers (MIS-0059), the workflow leftovers (MIS-0060). The harness's `soak` fields keep their names.

## Context

DEC-0066, NB-0112, `work/runs/MIS-0058/fix-round-1.md` ("Runs"), `docs/cache.md` ("Turning it on"), `docs/corpus.md` ("The soak"), `tests/corpus/mdx/`.

## Spikes

None: the corpus cause is read above; it is confirmed by the dispatch of C1.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| K1 | the corpus sees `mdx .#format` | `cargo xtask corpus --check-manifests` passes; a `corpus.yml` `workflow_dispatch` run on the branch: `replay` and `report` green, summary without `blind`, `soak: week counted` |
| K2 | on by default, off by the user | tests in `crates/codebase/tests/cache_run.rs`: a fresh `CODEBASE_HOME` with no configuration gives a hit on the second run; `--no-cache` and `[cache] enabled = false` give no lookup; `--cache` with `enabled = false` gives a hit; the line on standard error; `--summarize` with the cache off names the reason. Each default case fails on the code before |
| K3 | a repository turns it off only | tests in `crates/codebase-contract/tests/` and `crates/codebase/tests/cache_run.rs`: `[cache] enabled = false` in `codebase.toml` and in a path layer give no lookup, with and without `--cache`; `enabled = true` gives CBK-0613 exit 2 through `codebase check` and `codebase run`; an unknown key in `[cache]` is refused; `json_schema` passes with the regenerated schema |
| K4 | documented | `docs/cache.md` (the default, the four ways off, CBK-0613), `docs/corpus.md` (what a red or blind weekly run means under DEC-0066, no week count), `docs/run.md`, `docs/ci.md`, `docs/store.md` lines that said "off by default"; `design/01`, `design/06`, `design/12` lines on the eight weeks point at DEC-0066; NB-0112 N2 set fixed |

## Stop when

- The default-on change breaks more than about 30 existing tests, or a test needs a change in a crate outside `touches`: record which and ask.
- The corpus dispatch of K1 is still blind on `mdx .#format`, or blind on another task: record the run and ask.
- A user's machine configuration and the repository disagree in a way C2 and C3 do not settle.

## Log

- 2026-12-05, thread (coder for the owner's request in chat, 2026-12-05: "si on est bon que les tests passent on active"): contract written from DEC-0066 and NB-0112 N2, lint of `work/prompts/contract.md` passed (touches per milestone, commands exist: `cargo xtask corpus --check-manifests`, `cache_run.rs`, `json_schema.rs`; the corpus dispatch runs on the branch, as MIS-0058's did; no owner input; one kind of change; decisions agree). MIS-0060 is taken by the workflow leftovers on another branch. `ready`.
- 2026-12-05, coder: K1 to K4 done on `claude/project-thread-v86cn1`, report in `work/runs/MIS-0061/report.md`. CI 47520631156 green on the contract and corpus commit; corpus dispatch 47520601871 on `d81a349` (result below). `review`.
- 2026-12-05, coder: corpus dispatch 47520601871 on `d81a349` (overlay fix, before the code): `replay` and `report` green, 15 repositories, 90 commits, 0 false hits, 0 missed affected, `soak: week counted` (mdx `.#format` no longer blind). The default-on code changes no corpus input (the harness passes `--cache`/`--no-cache` itself). CI 47521510355 green on `77befed`.
- 2026-12-05, reviewer (Sonnet): `review.md`, verdict valid, no blocking finding. Notebook: NB-0115 (it was first numbered NB-0113, which MIS-0059 had taken). `done`.
