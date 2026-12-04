+++
id = "DEC-0063"
title = "What a cache hit skips: the process, its attempts, its slot and its timeout, never its place in the graph; what is never cached"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0004", "MIS-0053", "MIS-0055", "MIS-0056", "design/06"]
+++

## Context

`design/06` §6 says how outputs are captured and restored and that logs are outputs too; §11 says a flaky task is never cached; §15 lists the failure modes (C1 undeclared input, C7 a file changed during the run, C9 incomplete outputs, C10 stale outputs). Since then the runner gained retries and flaky states, resource classes held across retries (`docs/resources.md`), JUnit reports read after each attempt (`docs/run.md`), observe mode (`docs/observe.md`), and workflow steps and gates (DEC-0057). The `rust` layer declares `outputs = ["/target/**"]` for both `clippy` and `test` of every crate: the same shared, incremental directory of cargo, claimed by many tasks.

## Options

a. A hit only for tasks with outputs, restored; check tasks (fmt, lint, tests) always run.
b. A hit for any task with a key: no process, outputs restored, logs replayed; a fixed list of cases that are never cached.
c. A hit that still runs the task in the background to compare (verify on every hit).

## Choice

Option b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **A hit skips**: starting a process, every attempt and retry, the slot of its `resources.class` and the `--jobs` slots, and the timeout. It **does**: delete the files that match its output globs inside its project (never following a link, never outside the project), materialise the recorded files, directories, executable bits and links (a link whose target leaves the project is refused and the hit becomes a miss), replay its standard output and error with its prefix as recorded, read its JUnit `reports` from the restored files when they are outputs, and end the task `ok`. In the summary and the JSON the task is `ok` with `cache: hit`; in the step report a step whose tasks were all hits says `success (cached)` (DEC-0059).
2. **A hit never skips its place in the graph.** Its needs are run (or hit) first, its key is computed when it is ready (DEC-0060), and its dependants start after it as after any success. A gate or a step barrier is never cached: it has no process.
3. **A miss** runs the task exactly as without the cache, then stores a record only when every condition of 4 holds.
4. **Never stored** (the task still runs, the reason is recorded for `--summarize`):
   - the task has no key (DEC-0060 6), or `cache = false`;
   - the attempt that ended it did not succeed, or the task is `flaky` (it failed then passed: `design/06` §11), or it was interrupted;
   - an input changed during the run: the digests of its inputs, taken again after it ends, differ from those of the key (C7);
   - its output globs overlap the output globs of another task of the plan (the `rust` layer's `/target/**` of `clippy` and `test`): a restore would delete or replace files another task owns;
   - the outputs exceed the record's bounds (100,000 files or 4 GiB in total), or capturing them failed (a full disk): one warning line with its code;
   - `persistent = true` (refused by `run` anyway), and the built-in `codebase:check` (DEC-0062).
5. **Never read either**: with `--observe`, the cache is neither read nor written (observe needs the task to really run); with `--no-cache`; and while the cache is off (DEC-0064).
6. **Failures are never cached** in schema 1: `cache_failures` of `design/06` §6 is not built.
7. **The `rust` layer** stops declaring `/target/**` as an output of `clippy` and `test`: it is cargo's incremental state, not their result, and the result of a check task is its exit status and its logs. The change is made with the layer's next release (MIS-0053), so the tasks of a Rust repository can be hits.

## Consequences

- A repository's check tasks (format, lint, tests) become hits when nothing they read changed, which is most of the value for agents running many worktrees.
- Two tasks that claim the same output paths are reported as uncacheable rather than restored over each other.
- A flaky or failing task always runs again.

## Revisit

When a corpus repository needs cached failures (lint), outputs larger than the bounds, or a restore that keeps unchanged files in place instead of deleting them first.
