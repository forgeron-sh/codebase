# MIS-0055 report (coder, full lane T2, condensed by the orchestrator)

Mission status `review`. The harness refused the coder's own report.md; this is the condensed version.

## Built
- `codebase-cache` `store`: machine-wide `$CODEBASE_HOME/cache` (`cas/`, `ac/`, `last/`, `tmp/`, `.locks/store.lock`); blobs first, record last, verified reads, shared lock per run; `put_tree`/`read_tree`; codes CBK-0605 to 0609; debug-only failure hook.
- `codebase-run`: `Executor::restore(task) -> bool` asked once per ready task before slot logic; a hit ends `ok` with 0 attempts, no events, no slot; run document gets `cache{status,key,reason}` (schema updated); summary shows `cached`.
- `codebase-report`: "successful in X (cached)". `codebase-broker`: `[cache]` table (`enabled`, `max_size`), `Config::load_for_cache`.
- binary: `--cache` and `--no-cache` (together exit 2); `src/cache/{outputs,capture,restore}.rs` (confined walk, capture, two-phase restore: plan validates, apply writes); `src/run/cache.rs` (keys when ready, C7 recheck, log capture and replay, reasons).
- Docs: `docs/cache.md` and the other docs; stale "no cache" sentences replaced.

## Milestones
J1 store tests incl. 200 killed children; J2 `cache_run` (24 tests: hit skips process, input change reruns, flags and config, replay golden, `success (cached)`); J3 restore tests (tree equals a real run's, stale files removed, link leaving the project refused, record outside the outputs refused); J4 reasons (uncacheable cases store nothing); J5 `cache_worktrees` (two git worktrees share a home, 50 rounds of two concurrent processes, a killed run, read-only store); J6 docs, `codes.rs`, gate: fmt, clippy clean, nextest 1792 passed 11 skipped, deny ok, gitleaks no leaks; all existing run/observe/broker tests unchanged with the cache off.

## Deviations
Hit signalled through `restore` (Ok, attempts 0), not a new event; statuses `hit`, `miss` (with reason), `uncacheable`, `off`; no flag reads `config.toml` `[cache]` through `load_for_cache` (bad value CBK-0537, exit 2); files and links recorded flat, empty directory an `OutputDirectory`; no copy of CBK-0493 in the store crate; key tree listed again after each task and once more for C7; `max_size` parsed and validated but not applied until MIS-0056; `LogSegments` unused.

## Tests changed after their commit
store.rs (chaos test returns a bool and asserts at least 150 kills; relative home expects CBK-0605); cache_run.rs (target `packages/a#build`, snapshot paths relative, through-link test crafts its record, indexing removed); explain_hash.rs (code count only key codes, below 605); `cache_worktrees.rs` and `codes.rs` were written after the implementation.

## Not checked (Linux only here)
Windows/macOS: links, exec bits, restore of a link (Windows refuses a record holding one, CBK-0607), `Child::kill` semantics, the permission test (skipped on Windows and as root). A directory swapped for a link between a check and a write by another process of the same user is out of reach of `std` (documented in the limits).

## Pre-existing, not from this mission
`cargo doc -D warnings` fails on `crates/codebase/src/scaffold/confined.rs:215` (ambiguous link); `slots` test of codebase-broker flaked once on the base.
