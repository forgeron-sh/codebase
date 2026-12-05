+++
id = "INI-0004"
title = "Local cache behind a gate"
justified_by = ["DEC-0023", "DEC-0054", "DEC-0055", "DEC-0056", "DEC-0060", "DEC-0061", "DEC-0062", "DEC-0063", "DEC-0064"]
status = "done"
+++

## Outcome

A machine-wide task cache, local only, shared by every repository and every git worktree of the user that uses the same `CODEBASE_HOME` (DEC-0023). Keys follow a versioned specification (DEC-0060) and are printed in full by `codebase explain hash`; a run explains each miss (`--summarize`); `codebase cache stats`, `gc` and `verify` look after the store. The cache **ships off by default and usable explicitly** (`--cache`, or `[cache] enabled` in the machine configuration) before the soak; it becomes **on by default only after the differential corpus has run clean for eight consecutive weeks** (DEC-0064). No remote cache: that is INI-0006, which waits for the default.

## What was built since this initiative was written, and what it changes

- **The runner** (`codebase run`, MIS-0026, `docs/run.md`): a pure scheduler in `codebase-run` over an executor the binary gives, retries and flaky states, timeouts, Ctrl-C, strict environment, a summary and a `codebase-run/1` JSON (MIS-0041). A hit is a way of ending a task without a process (DEC-0063); the scheduler and the JSON gain it, nothing else of them changes.
- **The resource broker** (MIS-0027, `docs/resources.md`): machine-wide slots under `$CODEBASE_HOME/locks/slots`, advisory locks through `std`, no daemon. A hit takes no slot (DEC-0063); the store uses the same kind of lock for its own garbage collection (DEC-0061).
- **The tool store and its locks** (MIS-0021, MIS-0024, `docs/store.md`): `$CODEBASE_HOME/tools`, temporary names and renames, per-tool locks, `write_atomic`. The cache store is built the same way under `$CODEBASE_HOME/cache` (DEC-0061), next to `cache/releases`.
- **The toolchain identity** (MIS-0023, `docs/exec.md`): one digest for the tools on a task's PATH and the native files; it is the `toolchain` component of the key (DEC-0060).
- **`--affected`** (MIS-0039, DEC-0055): the rules of what can change a task. The key agrees with them: a task's key changes whenever `--affected` would report it for a reason of content, including a change in a project its project depends on (DEC-0060).
- **Observe** (MIS-0042, `docs/observe.md`): a write diff outside outputs, per task. It is C1's detector in the corpus; with `--observe` the cache is neither read nor written (DEC-0063).
- **Workflows as a graph** (INI-0012, DEC-0056 to DEC-0059): the cache keys the task instances of the graph (matrix values are in the key), never steps or gates, and a step whose tasks were all hits says `success (cached)` in the check report.

## Entry criteria

- For the opt-in cache (MIS-0054 to MIS-0056): INI-0003 done for the Codebase side (it is); MIS-0051 done (the matrix instances are what the key identifies) and, for MIS-0055, MIS-0052 (the report shows hits).
- For the gate (MIS-0057 and the soak): MIS-0056 done; a corpus of at least 15 repositories assembled (MIS-0057 assembles it).

## Exit criteria

1. With `--cache`, a task whose key is unchanged is restored and replayed instead of run, in the same worktree and in another worktree of the same machine (`cache stats` reports the hits across worktrees: dogfooding milestone D6 of `design/12` §5).
2. `codebase explain hash` prints every component of a key; the keys of the golden fixtures are the same on Linux, macOS and Windows for the same `--platform`.
3. `--summarize` names the first component that changed for every miss.
4. ~~The differential corpus has run clean for eight consecutive weeks; then a mission turns the cache on by default.~~ Superseded by DEC-0066 (2026-12-05): no soak count; the cache is on by default once the tests and the corpus are green (MIS-0061, done).

## Effort

Opt-in cache: about 4 to 6 weeks (estimate), three missions. Corpus and harness: 1 to 2 weeks, then 8 weeks of soak. Kill criteria in `design/12` §6 (any false hit in weeks 5 to 8 resets the soak; two resets keep the cache opt-in).

## Missions

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0039 | `plan --affected` and `run --affected` (DEC-0055) | none | T1, done |
| MIS-0054 | the key, schema 1, and `codebase explain hash`; spike S7 (DEC-0054's encoding check) | MIS-0051 | T2 |
| MIS-0055 | the store, hits, restore and replay, opt-in | MIS-0054, MIS-0052 | T2 |
| MIS-0056 | `--summarize`, `cache stats`, `cache gc`, `cache verify`, the cost of hashing | MIS-0055 | T2 |
| MIS-0057 | the differential corpus of at least 15 repositories and the weekly soak job | MIS-0056 | T2, done |
| MIS-0058 | `cache verify` never writes through an absolute link, the blind weeks are not counted, the corpus replays as its own user | MIS-0057 | T2, done |
| MIS-0061 | the cache on by default, `--no-cache`, machine and repository opt-out (DEC-0066) | MIS-0058 | T2, done |

The contracts of the cache missions follow DEC-0054 (one key, `ActionResult` records), DEC-0060 to DEC-0064. Pruning of lockfile entries (`design/06` §4.1), `cache_failures`, reflinks and the turbo and moon differential (`design/06` §15, test 4) are not in these missions: each comes with a measurement or a corpus case that asks for it.

## Log

- 2026-12-03: MIS-0039 (`--affected`) done, before the corpus, as DEC-0055 allows.
- 2026-12-04, orchestrator, under the owner's delegation: refreshed for what was built since (runner, broker, store and locks, identity, `--affected`, observe) and for its dependency on INI-0012 (DEC-0056). The delivery is cut so that the cache ships opt-in before the soak (DEC-0064, superseding DEC-0024); the key, the store, the environment and what a hit skips are settled by DEC-0060 to DEC-0063 (DEC-0060 supersedes DEC-0022). The corpus is now an entry criterion of the gate only. Missions MIS-0054 to MIS-0057 written, all `blocked` on their `depends_on`.
- 2026-12-04, orchestrator: MIS-0057 done. First corpus run (`workflow_dispatch`, run 47443920805 on `main`): clean, 0 false hits, 0 missed affected. The soak counts the weekly scheduled runs from the next one on.
- 2026-12-05, orchestrator: status `running` (MIS-0054 to MIS-0057 done, MIS-0058 in review). DEC-0066 (owner) supersedes DEC-0064: the cache goes on by default as soon as the tests and the corpus are green, no soak count; a user turns it off (`--no-cache`, machine config), a repository can only turn it off. The mission that does it is the next cache mission after MIS-0058.
- 2026-12-05: MIS-0058 done (PR 63): `cache verify` never writes through an absolute link, a blind week is not counted, the corpus replays as its own user. Next: the mission that turns the cache on by default (DEC-0066), once the `mdx .#format` blindness is understood (NB-0112 N2).
- 2026-12-05: MIS-0061 (PR 65) turns the cache on by default (DEC-0066) and fixes the blind `mdx .#format` of the corpus (NB-0112 N2): the overlay ran `prettier --check` beside tests that write into the tree.
- 2026-12-05, status `done`: every mission of the table is done and exit criteria 1 to 3 are met; criterion 4 (eight weeks of soak) is superseded by DEC-0066 and met by MIS-0061. The weekly corpus keeps running: a false hit on it is a release blocker fixed by the next mission (`design/12` §6). What is left of the cache is other initiatives: the persistent stat cache (NB-0106) and the remote cache (INI-0006).
- 2026-12-05, MIS-0067: the persistent stat cache of `design/06` §12 is built (it is no longer out of this initiative): a warm no-op run keeps the digests of the files across runs and the listing across hits, with the keys of the code before. On a generated repository of 10,002 files and 2,000 tasks the warm run goes from 99.7 s to 4.0 s (keys 3.6 %), on this repository from 6.4 s to 0.47 s (keys 10 %), inside the 10 % budget of DEC-0021 and DEC-0060 (NB-0106 V5 and NB-0107 N6 fixed).
