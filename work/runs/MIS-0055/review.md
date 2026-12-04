# MIS-0055 review, round 1 (reviewer, full lane)

Reviewed sha: `ec89ba4` (branch `claude/optimistic-ptolemy-frzxhv`), base `97d2bf4`. Round 1 of at most 3.

## Verdict: not valid

Four blocking findings (B1 to B4). The hit path, the confinement of a restore, the opt-in, the kill tests and the concurrency tests held under attack. What fails is the handling of a restore that does not complete, and what a miss records.

| Id | Blocking finding | Milestone |
| --- | --- | --- |
| B1 | A blob that fails verification during a hit is never removed in a run: the record is, the blob stays, and a same-size corrupt blob is kept for ever (`name_blob` keeps an existing name). The cache never heals for that content; every run warns and misses. | S2 and J1 ("removes the record and the blob") |
| B2 | A restore is not two-phase for file blobs. `restore::plan` verifies the logs and the trees only; each file blob is verified while `apply` copies it, after the stale outputs were deleted. A bad blob leaves the stale files deleted and a partial or corrupt file in the tree, and a task that does not rewrite that file then has it recorded as valid. `docs/cache.md` says the opposite. | S3, J3, DEC-0063 1 |
| B3 | A miss records every file the globs match after the run, including files the task did not write (stale files already in the tree). They are shipped to every other worktree as outputs of a key that does not describe them: a false hit. | J3 ("tree after a hit equals the tree after a real run"), DEC-0063 |
| B4 | `&hex[..12]` slicing in library code (`crates/codebase/src/run/cache.rs:482`). `AGENTS.md` forbids indexing in library code; clippy's `indexing_slicing` does not see `str` slices. It cannot panic (`hex()` is 64 ASCII characters); trivial fix with `get(..12)`. | AGENTS.md rule |

## Commands (my own `CARGO_TARGET_DIR`, `CARGO_PROFILE_DEV_DEBUG=0`, on `ec89ba4`)

No CI run was cited: I ran the whole gate.

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1792 run, 1792 passed, 11 skipped, 132.8 s |
| `cargo xtask shop --check` | clean (`examples/` equals a fresh generation) |
| `codebase check` | 0 errors, 0 warnings |
| `codebase check --strict --delegates` | exit 0 with gitleaks 8.30.0 on the PATH (exit 4 without it: the delegate is not installed by the gate) |
| `cargo deny check` | advisories, bans, licenses, sources ok (a warning on `deny.toml:177`, unmatched wrapper `codebase-run`, not touched by this diff) |
| `cargo xtask lint-selftest` | passed |
| gitleaks 8.30.0 `detect --no-git` on the worktree | no leaks |

Repeated 5 times in a row (times are the nextest wall time of the whole binary):

| Check | Runs | Times |
| --- | --- | --- |
| `cache_worktrees` (5 tests, including `fifty_rounds_of_two_concurrent_processes_agree`) | 5 of 5 green | 2.74 s, 2.82 s, 2.93 s, 2.94 s, 2.97 s |
| `codebase-cache --test store` (27 tests, including `two_hundred_children_killed_at_a_stage_leave_a_sound_store`) | 5 of 5 green | 1.40 s, 1.46 s, 1.50 s, 1.50 s, 1.60 s (the chaos test alone 1.24 to 1.42 s) |
| `cache_run` (24 tests) | 5 of 5 green | 1.04 s, 1.07 s, 1.12 s, 1.17 s, 1.24 s |

New checks on the old code: at `bf1e7d1` (the commit of the `cache_run` tests, before the code) `cache_run` gives 23 failed and 1 passed (`fixture_tool`); the test commits `da9a5ee`, `2b4852a`, `4acba5b` and `bf1e7d1` each compile on their own (`cargo check --tests` of their crate). A tests-first order holds for the store, the run state machine, the report, the broker and `cache_run`; `cache_worktrees.rs` and `codes.rs` came after the code (the report says so).

## Milestones and their checks

| Id | Check that makes it true | Held? |
| --- | --- | --- |
| J1 | `codebase-cache --test store`: round trip, record never visible before its blobs (hook), 200 children (the test asserts at least 150 were killed, not 200), flipped byte, planted link at `ac/sha256/<2>`. The "flipped byte removes the record and the blob" test calls `store.discard(&key, Some(&digest))` by hand; the run never does (B1). | partly (B1) |
| J2 | `cache_run`: `a_task_runs_once_over_two_runs...`, `changing_an_input...`, `without_the_cache_nothing_changes...`, `the_configuration_turns_the_cache_on...`, `a_hit_replays_the_lines...` (compares stdout and stderr separately, so the order between the two streams is not tested: N1), `a_hit_takes_no_slot_of_its_class`, `a_workflow_whose_tasks_all_hit_says_success_cached`. | yes, with N1 |
| J3 | `cache_run`: `the_tree_after_a_hit_equals_the_tree_after_a_real_run`, `a_record_that_names_a_path_outside_the_outputs_is_refused`, `a_link_that_leaves_the_project_is_refused...`, `a_file_is_never_written_through_a_link`, `a_link_inside_the_outputs_is_removed_not_followed`. No test of a corrupt file blob mid-restore (B2) or of a stale file already in the tree at a miss (B3). | partly (B2, B3) |
| J4 | `cache_run`: one test per case (failing, flaky, interrupted, input changed, overlap, keyless, `cache = false`, `codebase:check`, `--observe`, bound through `CODEBASE_TEST_CACHE_MAX_FILES`, capture failure through `CODEBASE_TEST_CACHE_FAIL`). I reproduced each from the real binary (below). | yes |
| J5 | `cache_worktrees`: two git worktrees, 50 rounds, a killed run, a read-only store. Linux only here; see "macOS and Windows". | yes on Linux |
| J6 | docs of S4, `codes.rs`, gate, goldens. Two doc sentences are false (B2, N1). With the cache off, `plan`, the run summary and the run JSON are byte identical to the base binary (below). | partly (docs) |

## What I attacked, with the real binary and real git repositories

Scratch repositories and a protobuf forger lived outside the repository; the binary is `target/debug/codebase` built from this sha, the base binary from `origin/main`.

### 1. False hits

- Input changed, a new untracked file under the input globs, an input mode change: each ran again. Reverting an input is a hit. A hashed variable changed (`BUILD_MODE` x to y, unset against empty): each a miss. `--platform` changed: a miss, and a hit on the same platform after. A task that `needs` another: changing the source ran both (the dependant's key follows the generated file).
- Outputs edited on disk, extra file added in the outputs, outputs deleted: the next run is a hit and the tree is exactly the record (edit reverted, extra file removed, deleted files back).
- A run killed by `kill -9` at a random point (60 rounds, a task writing 400 files, all 60 killed alive): no record naming a missing blob, no temporary name left after the next run, the next run succeeds with no warning. Ctrl-C (SIGINT): exit 130, nothing stored, `cache.reason = "the run was interrupted"`, the next run is a miss.
- C7: a task that appends to its own input (`c7`) and one that writes an input path declared as its output (`selfout`): never stored, `reason` says an input changed, never a hit.
- A task that writes outside its declared outputs (`undeclared.txt`) is stored and hit, and the undeclared file is not there after a hit (N5).
- Tool identity: not attacked (it needs a store of installed tools and the network); only the platform component.
- `pass` value changed: a hit that replays the old value (documented in DEC-0062; see N2 for the log).

### 2. Restore as an attack surface (forged records written straight into `ac/`)

Every record below was forged from a real one with a protobuf rewriter and then run with `--cache`. In every case nothing outside the project was written or deleted (a sentinel file beside the repository, a victim directory, `a/src/in.txt`, `.git/` all unchanged).

| Forged path or link | Result |
| --- | --- |
| `a/out/../../../escape.txt`, `/tmp/.../abs.txt`, `../escape.txt`, `a/../../escape.txt`, `.git/hooks/pre-commit`, `a/out/x\y`, `a/out/c:d`, a control character, `a//out/x`, `a/out/./x`, `a/out/`, empty | refused CBK-0607, record removed, task runs |
| `a/src/in.txt` (inside the project, not in the outputs) | refused CBK-0607 ("not covered by the outputs") |
| link `a/out/l` to `../../../sentinel`, `/etc/passwd`, `/tmp/.../victim`, `../../..`, empty, `C:\x` | refused CBK-0607, record removed |
| link to `../src/in.txt`, `res.txt`, `..`, `.`, `a/../../sentinel` | restored (they resolve inside the project, which is the contract's rule) |
| a file recorded inside a recorded link into `a/src` | refused ("inside ... a file or a link") |
| blob digest missing, or size lies, negative size | CBK-0606, record removed, task runs |

Working-tree attacks: `a/out` replaced by a link to a victim directory (the link is removed, not followed, the victim is intact); a directory where a file is recorded (replaced); a FIFO in the outputs (the walk never opens it: restore refused and capture refused, both with a warning, no hang); a non-UTF-8 file name in the outputs (refused CBK-0607 and CBK-0608, task runs); a setuid or world-writable output is restored as 0755 or 0644 (the bits are dropped, good: see N3 for the other direction); as user `nobody`, an output directory without write permission, a project directory without write permission, a store without write permission: each gives a warning with its code and the task runs, and a read-only store still serves hits; 100,001 output files: bound enforced (CBK-0609), nothing stored; a 70 MB log: CBK-0609, nothing stored (a 20 MB log is stored and replayed). Output of a non-UTF-8, huge or binary log is replayed with the same escaping.

What does not hold: a corrupted blob (B1, B2), stale files captured by a miss (B3), a contract whose `outputs` cover more than the task makes (N4), and a directory swapped for a link between a check and a write by another process of the same user (a documented limit of `std`).

### 3. The store

- Planted symbolic links at every `ac/sha256/<2>`, `cas/sha256/<2>` and at `tmp`: the write is refused (CBK-0608, "nothing was written through it") and nothing lands in the target. `CODEBASE_HOME` relative: CBK-0493, exit 2. `CODEBASE_HOME` a file: CBK-0605, the run goes on without the cache. A home inside the repository works and shows as `?? .home/` in `git status` (N6).
- Hash verified on read: a flipped byte of the same size is found on the copy (B1 for what follows); a truncated blob or a missing blob is found when the record is read.
- Permissions follow the umask: with umask 077 the directories are 0700 and the blobs 0400; with 022 the directories are 0755 and the blobs 0444 (N2).
- Concurrency: two worktrees, same home, 50 rounds of two processes starting from an empty store, then 50 more rounds of two hits: no failure, no warning, equal trees (my own run, besides the 5 runs of `cache_worktrees`). A shared lock is not blocked by another shared holder; an exclusive `flock` held by another process makes a run wait silently (N7). The lock is an advisory `flock`: a killed holder leaves no stale lock.

### 4. Log capture and replay

ANSI escape, NUL, an invalid UTF-8 byte and a last line with no newline are replayed with the same escaping and cuts as the run that stored them. The order between standard output and standard error is not kept (N1). A task that prints an environment value (a `pass` or `hashed` variable) has it stored verbatim in the log blob, replayed on every hit even after the value changed, and not mentioned in the docs (N2).

### 5. Opt-in

- Cache off (default): `codebase plan`, the run text and `run --json` are byte identical between the base binary and this one on a scratch repository (times masked; the only difference in a first comparison was the race between a task's stdout and stderr lines in my fixture, gone on the second run), no `$CODEBASE_HOME/cache` is created, and the JSON has no `cache` key.
- `--cache --no-cache`: exit 2. `[cache] enabled = "yes"`, `max_size = "lots"` and an unknown `[cache]` key: CBK-0537, exit 2, and `--no-cache` ignores the file. A broken `[resources]` table with no `[cache]` is left to the classes (exit 0, documented). The experimental line is printed once. `--observe --cache`: one line, no store created, `cache.status = "off"`.
- Per task (`--json`): failed (`miss`, "the task failed"), flaky (`miss`, "passed only on a retry", then a first-attempt success is stored: correct), timed out, `cache = false`, keyless, overlapping outputs (both tasks `uncacheable`), an unreadable output pattern, `persistent` (refused by `run` anyway: CBK-0528), `[env] mode = "loose"` (refused CBK-0527 before any key: N6 of NB-0104 is closed by the run). None stores a record and none is a hit the next time.

### 6. Run document

`schema/codebase-run-1.json` gains an optional `cache` object, not required, and the JSON of a cache-off run is unchanged byte for byte. A hit is `state: ok` with `attempts: 0` (see N8). The summary says `cached`; `success (cached)` is tested.

### 7. Code rules

No `unwrap`, `expect`, `panic!`, `unsafe` or array indexing added (checked on the diff of `src/`); B4 is the one slice. No dependency added (`Cargo.lock` and every `Cargo.toml` dependency table unchanged). `examples/` unchanged. Tests changed after their commit, all named by the coder: the chaos test (asserts at least 150 kills of 200 instead of 200: setup, but weaker than the J1 sentence), `explain_hash.rs` (the code count filters codes under 605: setup only, the equality is kept), `cache_run.rs`, `store.rs`. No decision or mission contract was edited (only the mission status and log).

## macOS and Windows

No CI job or nightly job runs macOS or Windows (`ci.yml` and `nightly.yml` have the matrix commented out), so a divergence there cannot be caught by CI. Needing those systems: the `#[cfg(not(unix))]` restore, capture and tree code (compiled by no job), the refusal of a record holding a link on Windows, the executable bit (always false on Windows), case-insensitive file systems (a record with `A` and `a`, or a file renamed by case: `create_new` fails after the stale outputs were already deleted, the same shape as B2; no test), Unicode normalisation of names, `Child::kill` semantics and the permission parts of `cache_worktrees`, and the cross-system equality of keys (NB-0104 N3).

## Findings in detail

### B1. A bad blob is never removed in a run (`crates/codebase/src/run/cache.rs:467` and `:471`, `crates/codebase-cache/src/store.rs` `name_blob`)

`Refusal::Blob` calls `self.store.discard(&task_key, None)`. The record goes, the blob stays. `name_blob` keeps an existing blob when `has_blob` is true, and `has_blob` compares the size only. Repro: run once; flip a byte of the `hello\n` blob keeping its size; run again three times with `a/out` removed. Each run prints `warning[CBK-0606] ... the bytes of the blob do not match its digest; the record was removed and the task runs`, each is a miss, and the corrupt blob is still on disk after the third (the new record names the same digest, so the corrupt file is kept). The cache never recovers for that content. S2 says "removes the record and the bad blob", J1 says "removes the record and the blob". The store test passes only because it passes the digest itself. Fix: `copy_to` returns the digest that failed; the restore passes it to `discard`; `name_blob` replaces a blob that fails verification (or `put` verifies on a name that exists); a test through `codebase run`.

### B2. A restore is not two-phase for file blobs (`crates/codebase/src/cache/restore.rs`, `plan` and `apply`)

`plan` reads the two logs and the trees (verified) and, for each file, checks that its digest is well formed. `Store::find` checks that the blob exists and has the right size. The bytes of a file blob are hashed in `apply`, in `store.copy_to(digest, &mut file)`, after `apply` has deleted every path the outputs cover. When the hash fails: the stale files are gone, a file with the bad bytes (the whole blob, written before the check) is left in the tree, `Refusal::Blob` is returned and the task runs on that tree. `docs/cache.md` (hit, step 3) says the record is checked "before anything is touched ... every blob can be read and matches its digest" and "the working tree as it was", and the code comment of `copy_to` says the caller removes the bad bytes; neither is done. Repro: a task whose script is `[ -e /tmp/skip ] || cp src/in.txt out/res.txt`; run it once (stored), flip a byte of the blob (same size), create `/tmp/skip`, remove `a/out`, run. The hit fails (CBK-0606), the task runs and writes nothing, and the leftover corrupt `res.txt` is captured into a new valid record (its digest is of the corrupt bytes). Every later hit restores the corrupt file and passes verification. A build tool that skips an output it considers up to date (make, tsc incremental) does exactly this. Fix: hash every file blob in `plan` (or write to a temporary name in the output directory and rename), and make `apply` undo what it wrote (and leave the stale files) when it fails midway; add a test with a corrupt file blob and a task that does not rewrite it.

### B3. A miss records files the task did not write (`crates/codebase/src/cache/capture.rs`, via `outputs.walk`)

Capture takes every path the globs cover after the run. Repro: `a/out/old.txt` ("left from an older build") exists before the first run; the task writes only `a/out/res.txt`; remove `a/out`; the next run is a hit and `a/out` holds `old.txt` and `res.txt`. A real run in a clean tree gives `res.txt` only. The stale file now belongs to the record of a key that does not describe it, and any other worktree or repository with that key receives it. The same happens after a refused restore (B2) or a failed restore of any kind (a read-only output directory leaves `stale` in the tree; the miss then stores it: I saw it in the record afterwards). The mission's capture sentence ("every file matching the output globs inside the project after the run") is followed to the letter, so this may need an owner decision: either the output paths are cleared before a miss runs (the miss then no longer runs "exactly as without the cache"), or only files that are new or changed since the task started are captured (list before, compare after), or the limit is accepted and written in `docs/cache.md`. Blocking because it is a false hit across worktrees, the first thing this mission must not do.

### B4. `&hex[..12]` (`crates/codebase/src/run/cache.rs:482`)

A slice of a `str` in library code. Use `hex.get(..12).unwrap_or(&hex)`.

## Notebook candidates (non-blocking)

- N1. The order between a task's standard output and standard error is lost on replay (all of stdout, then all of stderr; my run: out, err, out, err became out, out, err, err). Each stream alone is byte identical, and `a_hit_replays_the_lines_of_the_run_that_stored_them` compares them separately. `docs/run.md` ("replayed as the first run printed them") is false across the two streams; say so, or record the interleaving (`LogSegments` is in the record format and unused).
- N2. Logs and output files are stored verbatim and replayed, so a secret a task prints or writes (the value of a `pass` variable, a token in an output file) lives in the store (blobs 0444 under umask 022, directories 0755, in the user's home) and is replayed after the value changed. Nothing in `docs/cache.md` or DEC-0062 says it (DEC-0062 4 speaks of metadata only). Document it, and consider creating the store directories 0700.
- N3. A restore sets 0644 or 0755 explicitly, ignoring the umask and the recorded mode: an output the task wrote 0600 (a key, a token file) comes back 0644 for a user with umask 077. The dropped setuid and world-writable bits are right. Create with a mode that keeps the umask (`OpenOptionsExt::mode`) and set only the executable bit.
- N4. The globs of `outputs` are trusted without limit: with `outputs = ["/**"]` a hit removed an untracked, git-ignored file of mine (`notes.txt`) and replaced my `.env` with the one from the run that stored the record. Confined to the project, as specified, but a repository's contract can choose what a hit deletes. Consider refusing (uncacheable) outputs that cover the root of the project, a tracked file, or an input.
- N5. An undeclared write is not restored by a hit (C9). `docs/cache.md` limits do not say it; point at `--observe`.
- N6. A store inside the repository (`CODEBASE_HOME` under the root) is not refused; it shows as untracked and would be part of any glob like `**`.
- N7. A run waits up to 10 minutes for the store lock while a future collection holds it, printing nothing; say once that it waits.
- N8. A hit is `state: ok` with `attempts: 0`; the schema description of `attempts` and `docs/run.md` JSON section do not say that `ok` with 0 attempts now exists for a consumer that reads the first attempt.
- N9. The chaos test counts at least 150 of 200 killed children; make the stage of the kill deterministic (the hook already holds a write at each stage) so that all 200 are killed.
- N10. A restore that fails halfway (disk full, case collision on macOS) leaves a half-restored tree (same family as B2); the fix of B2 should cover it.
- N11. `fs::remove_dir(&full).ok()` and `write_last(...).ok()` swallow errors in `apply` and `last`; a directory that cannot be removed is silent.
- N12. Pre-existing, not from this mission: `deny.toml:177` unmatched wrapper warning; `cargo doc -D warnings` fails on `confined.rs:215`, as the report says.
