+++
id = "MIS-0056"
title = "Why it missed and what the store holds: `--summarize`, `codebase cache stats`, `cache gc` with eviction, `cache verify`, and the cost of hashing"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0055"]
decided = ["DEC-0061", "DEC-0060", "DEC-0062", "DEC-0063", "DEC-0064", "DEC-0021", "DEC-0023", "DEC-0039"]
touches = ["crates/codebase-cache/", "crates/codebase-run/", "schema/codebase-run-1.json", "crates/codebase-report/src/", "crates/codebase-report/tests/", "crates/codebase/src/main.rs", "crates/codebase/src/cache/", "crates/codebase/src/run/", "crates/codebase/tests/", "tests/fixtures/cache/", "tests/expect/cache/", "tests/expect/run/", "schema/codebase-cache-stats-1.json", "docs/cache.md", "docs/run.md", "docs/cli.md", "design/11-architecture-and-codebase.md", "Cargo.lock", "examples/", "work/notebook/", "work/runs/MIS-0056/"]
risk = "T2"
needs_owner = []
+++

## Objective

1. **`codebase run --cache --summarize`** says, for every task that missed, why: the first component of the key (DEC-0060 4, in its order) that differs from the key of the last record of the same task in this worktree, and for inputs the first path that differs with its two digests (`miss: input packages/sdk/src/index.ts changed (9c1e… → 41ab…)`), or `no earlier record`, and for every task that was not stored, the reason of DEC-0063 4. The same detail is in `codebase-run/1` (`cache.miss`), whether or not `--summarize` is given, when the cache is on.
2. **`codebase cache stats [--format text|json]`**: the store's size, records, blobs, and over the last 30 days the hits, misses and bytes restored, in total and per worktree, from the counters each run writes in `cache/stats/` (DEC-0061 7). This is what `design/12` D6 reads to report hits across worktrees.
3. **`codebase cache gc [--max <size>]`** and the automatic gc at the end of a run (DEC-0061 6): least recently used records first, then a mark and sweep of the blobs, under the store lock taken exclusively.
4. **`codebase cache verify [--sample <n>] [<target>...]`**: re-runs a sample of tasks whose current key has a record, without using the cache, and compares the outputs and exit status with the record; a task whose outputs differ is reported as not reproducible (`design/06` §15 C6). It never changes the store but to remove a record it proves wrong when `--fix` is given.
5. **The cost of hashing** is measured on a warm run with every task a hit, and a budget is set from it (DEC-0021's revisit and DEC-0060's: hashing above 10 % of a warm no-op).

## Why

DEC-0064 ships the cache opt-in with `explain hash` and `--summarize` before the soak: a user who turns it on must be able to see why it missed, how big it is, and check it. Without eviction the store of MIS-0055 only grows. T2: gc deletes from a store that concurrent runs read, and verify re-runs the user's tasks.

## Constraints

### V1. `--summarize`

- `cache/last/<sha256 of the worktree's root path and the task id>` holds the key of the last record of that task stored or hit from this worktree; the record names the preimage blob (MIS-0055), so two keys are compared component by component, inputs path by path, from the store alone, with no re-read of old files. A missing or unreadable preimage gives `no earlier record`, never an error.
- `--summarize` without `--cache` is a usage error (exit 2). It adds, after the summary (and before the check report when there is one), one line per task that missed or was not stored, in plan order; nothing for a hit. Values are never printed: a `hashed` variable is named with its digest change, never its value (DEC-0062 4).

### V2. `cache stats`

- Each run with the cache on writes one file `cache/stats/<run id>.json` (hits, misses, uncacheable, bytes restored, bytes stored, the worktree's root path digest and its name, the time) at its end, under a temporary name then renamed. `cache stats` reads the files of the last 30 days and the store; `--format json` is `codebase-cache-stats/1` (`schema/codebase-cache-stats-1.json`, generated). An unreadable file is counted and skipped, never fatal.

### V3. `cache gc`

- DEC-0061 6 exactly, with `[cache] max_size` (MIS-0055's reader) and `--max <size>` (sizes as `docs/resources.md` writes memory; `--max 0` empties the store). It waits for the exclusive lock up to 10 minutes (CBK code when it cannot), touches nothing outside `cache/` but `cache/releases/` is never touched, and prints what it removed (records, blobs, bytes).
- At the end of a run with the cache on, when the store is over its limit, gc runs if it takes the lock without waiting, else it is skipped with no line. Its time is not counted in any task's duration.
- A hit updates its record's modification time (MIS-0055 or here if it does not yet), so that least recently used means least recently hit or stored.

### V4. `cache verify`

- Chooses, among the tasks of the targets (all tasks of the plan when none is given) that have a key and a record, `--sample <n>` of them (default 10; a fixed order: by key, so that a run is repeatable), runs each without the cache in a temporary copy of the repository's working tree (never in the working tree itself), and compares exit status, the output tree (bytes, executable bits, links) and nothing else (logs may differ: timings). A difference is a finding with the task, the key and the first differing path; exit 1 when any task is not reproducible, 0 otherwise. `--fix` removes the records it proved wrong. The copy is removed at the end, also on Ctrl-C.

### V5. Measure and budget

- On this repository and on a generated repository of 2,000 projects and 10,000 input files, release build, the time of a warm `codebase run --cache check` where every task hits, split into planning, hashing, store reads, restores and replay, reported in the Log and in `docs/cache.md`. If hashing is above 10 % of that warm run, the Log says so and the persistent stat cache of `design/06` §12 is proposed as a new decision, not built here.

### V6. Common

Rules of `AGENTS.md`; no new dependency; chaos through the test hook of MIS-0055; codes continue in the `06xx` range, each once in `docs/cache.md`; targeted commands, then the full gate once before `review`.

## Spikes

None.

## Out of scope

The corpus and the soak (MIS-0057); the stat cache (V5 only proposes it); sampled verification on read; turning the cache on by default; a `.codebase/runs/` file in the repository (`design/06` §16 put the summary there; the run JSON of `--json` is that file now, and nothing of the cache writes into a repository: DEC-0061); the remote.

## Context

DEC-0061 (6, 7), DEC-0060 4, DEC-0062 4, DEC-0063 4, DEC-0064, DEC-0021; `design/06` §5, §12, §15 (C6, test strategy 6), §16 (`--summarize`); `design/12` §5 (D6); `docs/cache.md`, `docs/run.md`, `docs/resources.md`; MIS-0054, MIS-0055 (their Logs and reviews).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | every miss says why | `cargo nextest run -p codebase --test cache_summarize` (new): for a change of each component kind of DEC-0060 4 (an input's bytes, its executable bit, a symlink target, a `hashed` value, a `pass` name, an environment file, the toolchain identity, a matrix value, a dependency project file, a manifest, a lockfile, `codebase.lock`, a needed task's key, an output glob, `network`), the `--summarize` line names that component (and the path for inputs) and equals its golden; a first run says `no earlier record`; a `hashed` value never appears in any output (a canary value); `--summarize` without `--cache` exits 2; the JSON's `cache.miss` equals the line's content. |
| J2 | gc evicts the least recently used and never what a run needs | `cargo nextest run -p codebase-cache --test gc` and `-p codebase --test cache_gc`: a store over its limit keeps the most recently hit records and every blob they reach, removes the rest, orphan blobs and old temporary names, and fits the limit; `--max 0` empties it and `cache/releases/` is untouched; 200 rounds of gc started during a run's restores (the hook holds a restore mid-copy) never remove a blob of a record being restored (the restore completes and verifies); a run's automatic gc is skipped when another process holds the lock, and runs when none does. |
| J3 | stats across worktrees | `cargo nextest run -p codebase --test cache_stats`: two worktrees with one `CODEBASE_HOME`, a run in each, `cache stats --format json` gives the hits of the second worktree on records stored by the first, validates against the generated schema, and the text equals its golden (sizes and times masked). |
| J4 | verify finds what is not reproducible | `cargo nextest run -p codebase --test cache_verify`: a fixture task writing the current time into its output is reported not reproducible (exit 1) and `--fix` removes its record; a deterministic task is reported reproducible (exit 0); the working tree is unchanged by verify (its digest before and after); the temporary copy is gone after a normal end and after Ctrl-C (Unix). |
| J5 | measured, documented | V5's numbers in the Log and `docs/cache.md`; `docs/cache.md` (summarize, stats, gc, verify, eviction, the codes), `docs/cli.md`, `docs/run.md`; the full gate clean; outputs with the cache off unchanged. |

## Stop when

- Comparing two keys component by component needs something the preimage blob of MIS-0055 does not hold.
- gc cannot be made safe against concurrent restores with the store lock of DEC-0061.
- `verify` cannot run a task outside the working tree with the plan's environment and PATH unchanged.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0061, DEC-0064); `blocked` on `depends_on` (MIS-0055).
- 2026-12-04, coder: J1 to J5 done; the report is in the hand-back message (the harness refused report.md); the measurement of V5 is in `docs/cache.md` and NB-0106 (hashing is 90 % of a warm run on this repository and 94 % on 2,000 projects, listing the files again after every task is most of it; a stat cache decision is proposed there, not built); set `review`.
- 2026-12-04, orchestrator: review round 1 valid, no blocking finding (`work/runs/MIS-0056/review.md`). Set `done`. Leftovers in NB-0106 and NB-0107.
