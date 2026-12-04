+++
id = "MIS-0055"
title = "The local cache, opt-in: the machine-wide store, hits that skip the process, outputs restored, logs replayed, shared across worktrees"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0054", "MIS-0052"]
decided = ["DEC-0061", "DEC-0062", "DEC-0063", "DEC-0064", "DEC-0060", "DEC-0054", "DEC-0023", "DEC-0059", "DEC-0039"]
touches = ["crates/codebase-cache/", "crates/codebase-run/", "schema/codebase-run-1.json", "crates/codebase-report/src/", "crates/codebase-report/tests/", "crates/codebase-broker/src/config.rs", "crates/codebase-broker/tests/", "crates/codebase-store/src/home.rs", "crates/codebase/Cargo.toml", "crates/codebase/src/main.rs", "crates/codebase/src/cache/", "crates/codebase/src/run/", "crates/codebase/tests/", "tests/fixtures/cache/", "tests/fixtures/run/", "tests/expect/cache/", "tests/expect/run/", "docs/cache.md", "docs/run.md", "docs/resources.md", "docs/store.md", "docs/observe.md", "docs/cli.md", "design/11-architecture-and-codebase.md", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs", "examples/", "work/notebook/", "work/runs/MIS-0055/"]
risk = "T2"
needs_owner = []
+++

## Objective

With the cache turned on (`codebase run --cache`, or `[cache] enabled = true` in `$CODEBASE_HOME/config.toml`; `--no-cache` wins), `codebase run` computes each task's key when the task is ready (MIS-0054), and on a hit starts no process: it deletes the task's matching outputs, restores the recorded ones, replays its logs, and ends it `ok` with `cache: hit`. On a miss it runs the task as today and, when every condition of DEC-0063 4 holds, stores its outputs, logs and record in the machine-wide store `$CODEBASE_HOME/cache` (DEC-0061). A second worktree of the same repository on the same machine hits what the first stored. The cache is off by default and says it is experimental every time it is on (DEC-0064).

## Why

The opt-in delivery of DEC-0064: the cache usable before the soak, for the owners' agents that run many worktrees (DEC-0023, `design/12` D6). T2: it deletes and writes files in the user's repository from a store shared by every repository of the machine; a wrong restore destroys work, a wrong hit hides a failure.

## Constraints

### S1. Turning it on

- `--cache` and `--no-cache` on `codebase run` (together: exit 2). `[cache] enabled` (a bool) and `[cache] max_size` (MIS-0056 uses it) in `$CODEBASE_HOME/config.toml`, read by the function that reads `[resources]` today (`codebase-broker`'s configuration, CBK-0537 for an invalid file) or a sibling of it in the binary's configuration module: one reader of that file. Nothing in `codebase.toml` or a layer turns it on.
- When on: the line `codebase: the task cache is on (experimental, see docs/cache.md)` on standard error at the start, once. When off: no byte of any output changes (every existing `run_*` golden).
- `--observe` with the cache on: the cache is neither read nor written for that run, and one line says so (DEC-0063 5).

### S2. The store (`codebase-cache::store`)

- DEC-0061 1 to 5 exactly: `cache/cas/sha256/<2>/<64>`, `cache/ac/sha256/<2>/<64>`, `cache/last/`, `cache/stats/` (written in MIS-0056), `cache/tmp/`, `cache/.locks/store.lock`. Blobs: written under `tmp/`, synced, renamed; read-only once named; an existing name keeps the existing file. The record (`ActionResult`, MIS-0054's types) is written last, after every blob it names exists, and names the preimage blob of the key.
- Every run with the cache on holds `store.lock` shared (`std`'s file locking, as `docs/store.md` and `docs/resources.md` do) from its first read to its last write.
- A hit verifies every blob it restores or replays while copying it; a mismatch or a missing blob removes the record and the bad blob, prints one warning with its code, and the task runs (a miss).
- The home is the one of `docs/store.md` (`CODEBASE_HOME` or the default), through its one function; a home that is not absolute is CBK-0493 as there.

### S3. Hit and miss in the run

- The key is computed when the task is ready (DEC-0060 7). A keyless task, `cache = false`, a task with output globs overlapping those of another task of the plan, `persistent`, and `codebase:check` run as today, with the reason recorded (`codebase-run/1`'s new `cache` field of a task: `{"status": "hit" | "miss" | "off" | "uncacheable", "key"?, "reason"?}`; absent when the cache is off, so existing goldens are unchanged).
- A hit (DEC-0063 1): no process, no attempt, no slot of `--jobs` or of a class, no timeout; the output paths matching the task's output globs inside its project are deleted (never following a link, never outside the project), the recorded files, directories, executable bits and links are materialised (a link whose target leaves the project is refused: the record is not used, the task runs), the recorded stdout and stderr are written through the run's writer with the task's prefix, exactly as the task's lines were printed when it ran (same escaping, same cuts), its `reports` are read from the restored files when they match its outputs; the task is `ok`, its summary line `ok          <id>  cached  <d>`, its step in the check report `success (cached)` when every task of the step hit (DEC-0059 2).
- A miss runs the task exactly as without the cache. After it ends, a record is stored only when DEC-0063 4 allows: the task succeeded on its only attempt (a flaky task is never stored), was not interrupted, its inputs' digests taken again after it ended equal those of the key (C7), its outputs fit the bounds (100,000 files, 4 GiB) and were captured. Capture: every file matching the output globs inside the project after the run (`design/06` §6), with its executable bit; links stored as links (`design/06` §7); a directory recorded as a REAPI `Tree`. A capture that fails (a full disk, a file removed under it) leaves the task's state as it is, stores nothing, and prints one warning with its code.
- Two runs (two worktrees, two processes) that miss the same key at once both run the task; both may store; the second store keeps the first's blobs and replaces or keeps the record, never a mixture (the record is one rename).
- `codebase-run`'s state machine learns that a task may end without a process (a hit): through the executor's admission or a new event, whichever is smaller; it stays pure.

### S4. Codes and docs

Codes continue from MIS-0054's last in the `06xx` range, each described once in `docs/cache.md`. `docs/cache.md` gains the store, turning it on, what a hit does, what is never cached and why, the limits (the allowlist is not in the key, DEC-0062; a tool found by a script outside the PATH Codebase builds, as the `rust` layer's scripts search for cargo, is known to the key only through `rust-toolchain.toml` and the identity of the native files). `docs/run.md` and `docs/resources.md` say what a hit does to slots and classes; `docs/observe.md` that `--observe` turns the cache off; `docs/store.md` lists `cache/`.

### S5. Common

Rules of `AGENTS.md`; no new third-party dependency (`prost` and `sha2` are in); copies, not hard links, no reflink (DEC-0061 4); the CI portability lessons; the chaos tests use a test hook of the kind `codebase-store`'s `Options::test_hook` (stages of a store write where a test can hold or exit), `None` in every production path; targeted commands, then the full gate once before `review`.

## Spikes

None.

## Out of scope

`--summarize`, `cache stats`, `cache gc` and eviction, `cache verify` (MIS-0056: until then the store only grows, and `docs/cache.md` says so); the corpus (MIS-0057); cached failures; reflinks; the stat cache; the remote (INI-0006); turning the cache on by default.

## Context

DEC-0061, DEC-0062, DEC-0063, DEC-0064, DEC-0060, DEC-0054, DEC-0023, DEC-0059; `design/06` §5, §6, §7, §11, §15 (C7, C9, C10, C15, test strategy 6); `docs/cache.md` (MIS-0054), `docs/run.md`, `docs/resources.md`, `docs/store.md` (temporary names, locks, the test hook), `docs/observe.md`; MIS-0021, MIS-0024 (atomic writes, NB-0019, NB-0030), MIS-0026, MIS-0027 (the incident of the review: a holder file written through a planted symlink; the store's paths are built from digests only), MIS-0041 (reports), MIS-0042, MIS-0054.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the store writes atomically and reads verified | `cargo nextest run -p codebase-cache --test store`: a record and its blobs round-trip; a blob that exists is kept; a record is never visible before its blobs (the test hook holds the write after each stage and a reader sees no record); 200 child processes killed (`kill -9` on Unix, the process ended on Windows) at a random stage of a store leave only temporary names and orphan blobs, never a record naming a missing blob (checked by walking the store); a flipped byte in a blob or a removed blob turns the next read into a miss, removes the record and the blob, and gives the warning code; no path of the store is built from anything but digests and fixed names (a test plants a symbolic link at `cache/ac/sha256/<2>` and the write fails without writing through it). |
| J2 | hits skip the process, misses store | `cargo nextest run -p codebase --test cache_run` (new): with `--cache`, a fixture task that appends to a counter file outside the repository runs once over two runs (the second is a hit: the counter is unchanged, the summary says `cached`, the JSON `cache.status` is `hit`); changing an input runs it again; `--no-cache`, `[cache] enabled = false` and no option give no line and an output byte-identical to the existing goldens; `[cache] enabled = true` turns it on; the experimental line is printed once; a hit takes no class slot (a class with one slot held by another process does not delay it); a hit replays stdout and stderr with the task's prefix, byte-identical to the lines of the run that stored them (golden); a workflow whose tasks all hit shows `success (cached)` in the check report. |
| J3 | restore is exact and confined | in `cache_run`: for fixture tasks writing files, nested directories, an executable file, a relative link inside the project, and a file that existed before the run, the tree after a hit equals the tree after a real run (bytes, executable bits, link targets), and a stale file matching the output globs left before the hit is gone (C9, C10); a recorded link whose target leaves the project is refused and the task runs; nothing outside the task's project is deleted or written by a restore (a sentinel file next to the project, and one reached through a link inside the outputs, are unchanged). |
| J4 | never stored, and why | in `cache_run`: each case of DEC-0063 4 and 5 stores no record and gives its reason in `cache.reason`: a failing task, a flaky task (fails then passes on retry), an interrupted run, an input modified by the task during its run (C7), outputs overlapping another task's, a keyless task (no inputs; `^:outputs`), `cache = false`, `codebase:check`, `--observe`, outputs over the file bound (a test-lowered bound through the hook), a capture failure (the hook fails a write); each is then not a hit on the next run. |
| J5 | two worktrees, two processes | `cargo nextest run -p codebase --test cache_worktrees` (new): two `git worktree`s of one fixture repository with one `CODEBASE_HOME`: a task run in the first is a hit in the second; 50 rounds of two processes running the same plan at once in the two worktrees end with both runs successful, every record readable and verified, and the outputs of each worktree equal to a real run's; on the three systems in CI (Windows: the `kill` and permission parts as far as `std` allows, and the rest skipped with a message). |
| J6 | documented, nothing else changed | the docs of S4; the codes check; `design/11` §2 if a crate's line changes; the full gate clean; every existing `run_*`, `observe_*`, `broker_*` golden unchanged with the cache off. |

## Stop when

- A hit cannot be expressed in `codebase-run` without a process, a clock or a thread there.
- A restore would need to follow a link or write outside the project to reproduce a recorded tree.
- A record written by this mission cannot be read back by MIS-0054's types (the format of DEC-0054 would have to change).
- Turning the cache on would need a key in `codebase.toml` or a layer.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0061 to DEC-0064); `blocked` on `depends_on` (MIS-0054, MIS-0052).
- 2026-12-04, coder: J1 to J6 done; the report is in the hand-back message; set `review`.
- 2026-12-04, owner delegate (review round 1, B3): when the cache is on and a task is cacheable, the paths its `outputs` cover are deleted before a miss runs, so a record holds what the task wrote and nothing an older build left. This deviates from "a miss runs exactly as without the cache" (S2): an incremental tool loses its state in its outputs for a cached task. A task whose outputs cover a tracked file, an input or the whole project is uncacheable, never deleted, never restored. Said in `docs/cache.md`.
- 2026-12-04, owner delegate: review rounds 1 to 5 (B1 to B8, fix rounds 1 to 4; rounds 4 and 5 beyond the flow limit by delegation); round 5 valid. Set `done`. Leftovers in NB-0105.
