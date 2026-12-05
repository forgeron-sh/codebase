+++
id = "MIS-0067"
title = "A warm run does not list and hash the files of the repository again: a persistent stat cache of file digests and a listing kept across hits, with no false hit"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0061"]
decided = ["DEC-0021", "DEC-0060", "DEC-0061", "DEC-0063", "DEC-0066", "DEC-0065"]
touches = ["crates/codebase-cache/", "crates/codebase/src/run/", "crates/codebase/src/cache/", "crates/codebase/tests/", "docs/cache.md", "docs/run.md", "design/06-engine.md", "work/initiatives/INI-0004-local-cache-behind-a-gate.md", "work/notebook/", "work/runs/MIS-0067/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

On a warm run where every task is a hit, hashing is at most about 10 % of the run (the budget of DEC-0021 and DEC-0060), instead of 90 % to 94 % (NB-0106 V5, NB-0107 N6): the digest of a file is read from a persistent stat cache while the file's `(size, mtime, ctime, inode)` is the same, and the listing of the files is not made again after a task that wrote nothing the listing does not already hold. A key is never different from the key of the code before: the cache only skips work.

## Why

NB-0106 measured a warm run (release build, `CODEBASE_CACHE_TIMING=1`, `docs/cache.md` "The cost of hashing"): this repository (2,443 files, 318 tasks) 5.1 s with 4.6 s on keys; a generated repository (10,002 files, 2,000 tasks) 91 s with 85.5 s on keys. With the listing made once, 0.7 s and 6.6 s. Two causes: `On::finished` of `run/cache.rs` drops the listing after every ended task, hits included, so each later key runs `git ls-files` again (about 43 ms on 10,000 files) and reads the files again; and the files are read and hashed on every run. `design/06` §12 names the answer (a persistent stat cache, the technique of git's index) and DEC-0021 left the daemon out because of it. The owner asked for it on 2026-12-05 (the cache is on by default, DEC-0066, so its cost is now every user's).

## Constraints

### C1. The stat cache

- A new module of `codebase-cache` (pure: no process, only the file it is given) holds a map `path -> (size, mtime_ns, ctime_ns, inode, device?, recorded_ns, digest)` and its file format (versioned, written under a temporary name and renamed, so two runs at once never read a torn file; an unreadable, truncated or unknown-version file is ignored and replaced, never an error). Library rules of `AGENTS.md` (no indexing, no `unwrap`), no new dependency: the format is hand written.
- It lives in `$CODEBASE_HOME/meta/stat/`, one file per worktree (the SHA-256 of the root path, as the counters of `cache stats` already name a worktree), as `design/06` §12 says. `cache gc` and `cache stats` are not changed; the file is small (about 100 bytes a file) and replaced, not appended.
- An entry is **trusted** only when the file's stat equals the entry's on every recorded field, and the file was stable for at least 2 s before it was hashed (`max(mtime, ctime) + 2 s <= recorded_ns`, the "racy clean" rule of git). A file modified within 2 s of being hashed is hashed again, every time, until it is older. A time in the future (a network file system) is never trusted. This is what makes a file written twice within one timestamp tick a miss, never a false hit.
- The executable bit and links are read from the disk as today; only the digest of a regular file is cached. Any difference of size, time, inode or device is a re-read, and the entry is replaced. Entries of paths no longer listed are dropped when the file is saved.
- The cache is read when a run starts (once) and written when it ends, when something changed in it, and only by a run that has the task cache on; `--no-cache`, `--observe` and the machine and repository switches turn it off with the rest. `codebase explain hash` and `cache verify` may use it or not, but their output is the same either way.

### C2. The listing across hits

- After a task that ended, the files are listed again (as today) except after a **hit**, where the listing already held is kept when, and only when, the restore left the listing as `git ls-files` would give it now: every path the restore wrote is in the listing, or existed before the restore and was not listed (so it is ignored), and nothing listed was deleted and not written again, and no path written is a `.gitignore`, `.gitattributes`, `.ignore` or `.git*` file. In any other case the listing is made again. The files already stat in the run are forgotten after a hit (a restore changed them), so the next key reads their current stat.
- A task that ran (a miss, a task never cached, a built-in step) still drops the listing: it may have written anything.
- The coder may find a different, simpler rule that keeps the same equality (the kept listing equals a fresh one); C3 is what decides.

### C3. Correctness is checked against the old behaviour

- A differential test in `crates/codebase/tests/`: on a fixture repository with tracked, untracked, ignored and generated outputs, run the plan three ways (cache off for the stat cache, stat cache cold, stat cache warm) and assert the keys (`codebase explain hash` or the run JSON `cache.key`) are equal for every task, then repeat after each mutation: a rewrite with the same size and the same mtime (set with the system call, `utimes`, where the platform allows), a rewrite within the 2 s window, a replace by `rename` with a file of the same size, `chmod +x`, a deletion, a new untracked file, a file turned into a link and back, an output restored by a hit that was new, ignored, or deleted. A key that differs from the uncached one is a failure.
- A test that a hit does not keep a listing that differs from a fresh one: after each hit of a run, under a test-only hook (the run's `test_hook`, `run/cache.rs`), the kept listing equals a fresh `list_files`.
- Both kinds of test fail on a code where the racy rule or the listing rule is removed (the coder shows it by editing the code once, and says so in the report).
- A `corpus.yml` `workflow_dispatch` run on the branch is green with no false hit and no blind commit, and `soak: week counted` (DEC-0066: the corpus is the weekly guard; it replays 8 repositories by commits the cache has never seen with this code).

### C4. Measured

- The measurement of `docs/cache.md` ("The cost of hashing") is run again with the same method (release build, `CODEBASE_CACHE_TIMING=1`, three warm runs, this repository and a generated one of 10,002 files and 2,000 tasks; if no generator exists, a short script outside the repository, its text in the report) and the table of that section is replaced by the new numbers, old ones kept in a second column set. The goal is keys at most 15 % of a warm run on this repository; a result above it is reported with what is left (the numbers decide the next note), not hidden, and does not block the merge when the diff is correct.
- A cold run (no stat cache, first run) is no slower than 5 % than before.

### C5. Common

Rules of `AGENTS.md`; tests first, one commit per milestone; no new dependency; `docs/cache.md` (the stat cache, what it trusts and the 2 s rule, where it lives, "The cost of hashing" with the new numbers, the limitation lines that said there is none), `docs/run.md` if a line says the files are listed again, `design/06` §12 (built, with the revisit rule restated against the new numbers), INI-0004's Log and its list of what is out (the stat cache), NB-0106 V5 and NB-0107 N6 set fixed in the mission's own notebook note.

## Out of scope

The remote cache (INI-0006), a daemon, a file watcher, reading the git index directly instead of `git ls-files`, hashing in parallel, reflinks, `status --json`, the CI and xtask leftovers, the other notes of NB-0106 and NB-0107.

## Context

NB-0106 (the proposal V5), NB-0107 N6, `docs/cache.md` "The cost of hashing" and "Known limits", `design/06` §12, `crates/codebase/src/cache/tree.rs` (`DiskTree`, `hash_file`), `crates/codebase/src/cache/restore.rs` (`plan`, `apply`, `stale`), `crates/codebase/src/run/cache.rs` (`gather`, `On::finished`, `Spent`).

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | the stat cache module and its file format | unit tests in `crates/codebase-cache/tests/`: a round trip; a truncated, empty and unknown-version file is ignored; a changed size, mtime, ctime or inode is not trusted; the 2 s rule (a file stable for under 2 s is not trusted, a future time is not trusted); the file is replaced atomically |
| S2 | `DiskTree` reads digests through the stat cache and `On` loads it at the start and saves it at the end | `cargo test -p codebase` tests of `cache/tree.rs` (a second tree reads no file the first hashed; a changed file is read) and the differential test of C3 on the three modes |
| S3 | the listing is kept after a hit that left it as a fresh one | the listing tests of C3 (kept listing equals a fresh one after each hit, including new, ignored and deleted outputs) and a test that a miss still drops it |
| S4 | measured and documented | the table of `docs/cache.md` with the new numbers; keys at most 15 % of a warm run on this repository or the remaining cost named; the corpus dispatch of C3 green with `soak: week counted`; `cargo xtask corpus --check-manifests` passes |

## Stop when

- A test of C3 shows a key different from the uncached one that the rules of C1 and C2 cannot fix: stop, record the case, and set the mission `blocked`; the cache is never shipped with a known false hit.
- The corpus dispatch reports a false hit or a blind commit: record the run and the task, and ask.
- A change is needed outside `touches` (for example in `codebase-vcs` to list faster): record which file and why, and ask.

## Log

- 2026-12-05, coder (Sonnet): no spike. S1 `codebase-cache::stat` (tests commit `894cb8f` first, then the module); S2 and S3 in one code commit (the stat cache in `DiskTree`, the kept listing after a hit, tests `crates/codebase/tests/stat_cache.rs` first); S4 measured and documented. One change beyond the letter of C1 to C3, inside `touches`: the layout of a listing (projects, owned files, lockfiles) is made once for a listing (`cache/gather.rs`, `Layout`), since after the stat cache and the kept listing the keys were still 37 % of a warm run on this repository (65 % of the instructions were `Setup::new` walking every file for each key). Warm run on this repository 6.4 s to 0.47 s (keys 10 %), on a generated repository of 10,002 files and 2,000 tasks 99.7 s to 4.0 s (keys 3.6 %); cold run within 4 % (inside the spread). `cargo xtask corpus --check-manifests` passes. The corpus dispatch (C3, last item) is run by the orchestrator after the push. Report: `work/runs/MIS-0067/report.md`; notebook: NB-0116.

- 2026-12-05, thread: review valid (Sonnet, no blocking finding), CI green on 3a398bb, corpus dispatch 47534584885 green (replay and report). Warm run 6.4 s to 0.47 s here, 99.7 s to 4.0 s on 10,002 files.
