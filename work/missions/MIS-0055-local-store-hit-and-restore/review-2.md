# MIS-0055 review, round 2 (reviewer, full lane)

Reviewed sha: `08ebc82` (branch `claude/optimistic-ptolemy-frzxhv`; fix commits `f962e31` to `7cb7c85` on top of `af64cff`). Round 2 of at most 3. I am a fresh reviewer: every finding below was reproduced by me with the real binary (`target/debug/codebase` of this sha, built in my own `CARGO_TARGET_DIR`) on real git repositories created outside the repository.

## Verdict: not valid

B1 to B4 of round 1 are fixed, and the boundary of round 1 still holds. The fix for B3 (a miss deletes the paths its outputs cover before the task runs) is new behaviour and it can destroy data the user cannot get back. Two blocking findings (B5, B6), both reproduced.

| Id | Blocking finding | Milestone or rule |
| --- | --- | --- |
| B5 | An output pattern whose walk starts inside `.git` deletes the repository's `.git`. `outputs = ["/.git/**"]` removed the whole `.git` directory (the history) on the first cached run; `/.git/hooks/*` removed the hooks, `/.git/config` removed the config. The guard that skips `.git` only skips a child named `.git` while reading a directory (`crates/codebase/src/cache/outputs.rs:317`); a walk that starts at `.git` is never skipped, and `valid_path` (`:427`, `:435`) only refuses a record whose first component is `.git`, which `clean` does not consult. `docs/cache.md` ("Outputs": "`.git` is skipped") is false for these patterns. A contract is repository content, so a cloned repository can choose what a user with the cache on deletes. | J3 ("nothing outside ... is deleted"), DEC-0063 1, docs truth |
| B6 | The clean start deletes every untracked or git-ignored file the outputs cover, silently, on the first miss; only tracked files, inputs and `**` are protected. With `outputs = ["**/*.js"]` (a `tsc` that writes beside its sources, no tracked `.js`) the first `codebase run build --cache` deleted `packages/a/node_modules/dep/index.js`, an ignored `.env.js`, an ignored `notes.js`, and the uncommitted modification of a file in a nested git repository (`vendor/dep/index.js`, listed in `.gitignore`; its `.git` stayed, the work did not). `*.txt`, `notes.txt`, `/.env`, `**/.env`, `.*`, `**/node_modules/**` delete the files they name in the same way. Nothing is printed, no count, no list. With the cache off, `--no-cache` or `--observe` the same files survive (tested). A miss used to delete nothing; a hit already deleted what the outputs cover (DEC-0063 1), but a user's first run after turning the cache on is now enough, with no record needed. This is the data-loss case the mission names ("a wrong restore destroys work"), and the docs sentence "the paths its `outputs` cover are deleted before it starts" does not tell a reader that `node_modules` or an uncommitted nested repository is within reach of an extension glob. The delegate's boundary (tracked file, input, `**`) is implemented as written; it does not cover files git cannot give back. | Mission Why (T2), J3, DEC-0063 1 |

Suggested directions (owner's choice, not mine): (B5) refuse, as uncacheable and in `clean`, `restore` and `walk`, any path that is `.git` or under a directory named `.git` at any depth, and the store directory; test the starts `/.git/**`, `/.git/hooks/*`, `/.git/config`, `packages/a/.git/**`. (B6) the cheapest honest option is to make the first deletion visible and bounded: delete only what a previous record of the same task names or what is new, or refuse (uncacheable, with the reason) outputs that cover an untracked-and-ignored or nested-repository path the task did not write, or at least print one warning with the count and the first paths before `clean` removes files that are not tracked by git. Capturing only the files written since the task started (list before, compare after) avoids both the deletion and the false hit of B3 and would not need the deviation.

## Round 1 findings re-verified (own repros, real binary)

| Id | Result | How |
| --- | --- | --- |
| B1 bad blob never removed | fixed | Stored a task, flipped a byte of the blob keeping its size (`1\n` to `2\n`), removed `out`, ran 3 times: run 1 warns `CBK-0606 ... the record was removed and the task runs` for both projects that share the blob, the blob on disk is the valid one again (sha256 prefix `4355a46b19d3`), runs 2 and 3 are hits with no warning (counter 4 = 2 + 2, no further run). |
| B2 restore not two-phase | fixed | Same store, blob corrupted to `9\n`, a stale `out/stale.txt` present, a task that does not rewrite `res.txt` (`[ -e /tmp/rv2skip ] \|\| cp ...`): CBK-0606, no corrupt `res.txt` ever left in the tree, the task wrote nothing, the record stored afterwards is the empty directory, the next run is a hit that restores exactly that. `plan` now reads every file blob (`restore.rs`, `plan`, `store.verify_blob`); the old behaviour (partial file, stale deleted, corrupt file recorded as valid) is gone. |
| B3 a miss records files the task did not write | fixed for stale files the outputs cover | `out/old.txt` present before the first run: the first run leaves `res.txt` only, 3 blobs stored, a second worktree with its own `stale2.txt` gets `res.txt` only after the hit. The price is B6. |
| B4 `[..]` slice | fixed | `hex.get(..12).unwrap_or(&hex)` (`crates/codebase/src/run/cache.rs`, in the warning). I grepped every `[..]`, `[x..y]`, `[0]`, `[name]` in the non-test code of `crates/codebase/src/cache/`, `crates/codebase/src/run/cache.rs` and `crates/codebase-cache/src/` and the added lines of the fix: none; no `unwrap`, `expect`, `panic!`, `unreachable!`, `unsafe` added. |

### A restore or a miss that fails midway (real conditions)

| Condition | How I made it | Result |
| --- | --- | --- |
| Disk full | `packages/a/out` is a 100 KB tmpfs, a 45 KB output, a 50 KB filler plus a stale file, then a hit | The staging write fails with ENOSPC, nothing is deleted by the restore, the task then runs from the clean tree. See N13: the good record and its blob are discarded as if corrupt. |
| Read-only output directory | as user `nobody`, `out` 0555 with a stale file | CBK-0607 (`cannot be made: Permission denied`), CBK-0605 (`cannot be removed`), the task runs and is not stored, the record is kept, the other project is still a hit. |
| Rename refused | record has file `out/x`; the tree has a directory `out/x` holding a file the outputs exclude (`!out/x/keep`) | `CBK-0605 ... cannot be put in place: Is a directory`, no `.codebase-restore-*` left, the task runs, `keep` survives, the stored record is what the task wrote. The deleted stale files do not come back, as `docs/cache.md` says. |
| Case collision (macOS, Windows) | not testable on this Linux file system | not verified (N19). |
| Stale file before the first run | see B3 | files covered by the outputs are deleted, silently (B6). |
| Stale file after a refused restore | see B2 | the refused restore leaves the tree untouched; the miss that follows deletes the covered paths (same clean). |
| Kill -9 in the middle of a restore | 6 rounds, `codebase` killed 3 to 13 s into a 360 MB restore | The tree before is intact up to the staging (nothing deleted before the staging ends), but see N14: the partial `.codebase-restore-*` names stay. |

## Attacks on the clean start (B3 fix), with what survived

Each row: a fresh repository, `codebase run packages/a#build --cache`, sentinels outside the task's writes (an ignored `packages/a/notes.txt`, `packages/a/.env`, root `notes.txt` and `.env`, `packages/b/notes.txt`, `packages/a/node_modules/x/f.txt`, tracked `package.json`, `codebase.toml`, `src/in.txt`).

| Outputs | Result |
| --- | --- |
| `**`, `/**`, `**/*`, `./**`, `out/../**`, `../**`, `/packages/**`, `/packages/a/**`, `/**/*`, `**` with `!src/**` | uncacheable ("cover the whole project, or the repository"), nothing deleted |
| `*`, `*/**`, `.`, `/*`, `**/*.json`, `**/*.txt`, `/packages/*`, `/packages/*/**`, `../b/**` | uncacheable ("cover the tracked file ..."), nothing deleted |
| `../../../../x/**`, `/../../x/**`, `../../../**` (leave the repository) | uncacheable ("not one the matcher reads"), a victim directory outside intact |
| `/.git/**`, `/.git/hooks/*`, `/.git/config` | cacheable, `.git` (or its hooks, config) deleted: B5 |
| `**/.git/**`, `**/hooks/**` | `.git` untouched (the child skip works there) |
| `/notes.txt`, `/.env`, `**/.env`, `*.txt`, `notes.txt`, `.*`, `**/.*`, `**/node_modules/**` | cacheable, the named untracked or ignored file or `node_modules` content deleted: B6 |
| `**/*.js` with no tracked `.js` | deletes ignored `node_modules` `.js`, ignored `.env.js`, ignored `notes.js`: B6 |
| `**/*.js` over a nested git repository with an uncommitted change | the change is gone: B6 |
| `out/**` where `out` is a link to a directory outside, and `out/lnk` a link to it | the links are removed, the targets are intact (checked file by file) |
| `/shared/**` declared by both projects, and by one with a tracked file in `shared/` | both uncacheable (overlap); the single task is uncacheable ("cover the tracked file") |
| `needs` chain gen, use, over (use and over overlap) | gen and the dependants key correctly: after a source change `use` is a miss then a hit, `gen` follows; `use` and `over` uncacheable (overlap); counters show no extra run |
| `/.home/**` with `CODEBASE_HOME` inside the repository | the hit deletes the store that served it (N18) |
| `--observe --cache`, `--no-cache`, no flag, config `enabled = true` with `--no-cache`, cache off | `notes.txt` kept in every case; deleted only with the cache on |
| A task that fails after the clean, and one killed with `kill -9` mid-run | the previous outputs are gone; the partial output of the failed task is what is left (`p.txt`), nothing stored; after `kill -9` the output directory does not exist (N15, not documented) |

### Cache off: byte identical to the base

Base binary built from `36ebdb7` (the merge base). For `plan build`, `plan build --json`, `run use --jobs 1` (twice), `run use --jobs 1 --continue`, `run use --jobs 1 --observe`, and `run --json <file>` on a two-project repository with a `needs` chain: standard output, standard error and exit code are equal after masking times, and the `codebase-run/1` file has no `cache` key and is equal after masking times. `--jobs 2` differs only in the order of two tasks' lines (a race, also between two runs of the base). No `$CODEBASE_HOME/cache` is created. `explain hash` does not exist in the base. All `run_*`, `observe_*`, `broker_*` goldens pass in the workspace run.

## Boundary of round 1, re-checked

- Forged records written straight into `ac/` (same-length path rewrites of a real record): `packages/a/out/../../x`, `packages/a/src/res.txt` (inside the project, not covered), `.git/hooks/pre-commit_`, `/tmp/.../rs.txt` (absolute), `../../../rv2escape.txt`, `packages/a/out//res.tx`, `packages/a/out/./res.t`: every one refused CBK-0607, the record removed, the task ran, nothing outside the project written (a victim directory and the repository's `.git` unchanged). The link checks are unchanged code, covered by the existing `cache_run` link tests, which pass; I did not forge links again.
- Store permissions: with umask 000 the directories are 0700, the blobs 0400, the records and `last/` entries 0600; `.locks/store.lock` is 0666 (inside a 0700 directory, N17).
- Restore modes, stored from a task that made 4777, 0666, 0700, 0600 and 2775 files and a 1777 directory: umask 077 gives 0700/0600 files and 0700 directories, umask 022 gives 0755/0644, umask 000 gives 0755/0644 files. No setuid, setgid or world-writable bit on any restored file in any umask (N3 closed). Restored directories follow the umask as `mkdir` does, so 0777 under umask 000 (N17).
- Concurrency with real processes: two git worktrees, one `CODEBASE_HOME`, a task writing 200 files, 50 rounds of two simultaneous cold runs and then two simultaneous hits, twice (100 rounds): no failure, no warning, equal trees, 200 files each time. 60 rounds of `kill -9` at a random point followed by a run: no warning, correct tree every time; one temporary name stays in `cache/tmp` (a temporary name, as documented).
- Repeated 5 times in a row (nextest wall time): `cache_worktrees` (5 tests) 3.99, 3.89, 3.88, 4.21, 3.99 s; `codebase-cache --test store` (29 tests, with the 200-child chaos test, which now asserts 200 of 200) 2.53, 2.55, 2.71, 2.70, 2.84 s; `cache_run` (30 tests) 1.59, 1.66, 1.56, 1.51, 1.55 s. All green.

## Commands (own `CARGO_TARGET_DIR=/tmp/rv2-target`, `CARGO_PROFILE_DEV_DEBUG=0`, sha `08ebc82`; no CI run cited)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1802 run, 1802 passed, 11 skipped, 129.0 s |
| `cargo xtask shop --check` | clean |
| `codebase check` | 0 errors, 0 warnings, 1 info (delegate rule not evaluated) |
| `codebase check --strict --delegates` with `/tmp/gl` on the PATH | 0 errors, 0 warnings, 0 infos, exit 0 |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (the warning at `deny.toml:177`, unmatched wrapper `codebase-run`, is not from this diff: N12) |
| `cargo xtask lint-selftest` | passed |
| gitleaks `detect --no-git` on the worktree | no leaks |

No dependency added (`Cargo.lock`, every `Cargo.toml` and `deny.toml` unchanged since round 1). `examples/` unchanged. No decision edited; the mission file got one Log line (the owner delegate's deviation), which the Log is for.

### Tests first, and the new checks on the old code

Replayed commit by commit in a scratch worktree outside the repository with its own `CARGO_TARGET_DIR`: `f962e31` (tests of `cache_run`): `cargo check --tests` compiles and 5 of the 29 `cache_run` tests fail (`a_corrupt_blob_of_the_right_size_is_removed_and_the_cache_heals`, `a_corrupt_file_blob_is_never_left_in_the_tree_nor_recorded_as_valid`, `a_stale_file_before_the_first_run_is_neither_recorded_nor_restored`, `outputs_that_cover_a_tracked_file_an_input_or_the_project_are_never_cached`, `a_restore_keeps_the_umask_and_the_store_is_private`); `3a51d59` (tests of the store and `restore`): compiles, the same 5 plus 2 store tests (`a_put_replaces_a_blob_of_the_right_size_that_does_not_verify`, `the_store_is_the_owners_whatever_the_umask`) and the 2 `restore` unit tests fail; `5480034` (store fix): store green, 4 `cache_run` and 2 `restore` still fail; `b070e63` (code fix): everything green; `8e2ad0b` (documents test): `the_documents_say_what_a_replay_and_a_hit_do_not_keep` fails; `7cb7c85` (docs): green. Each commit compiles on its own. Assertions changed after their commit: only `store.rs` (150 of 200 killed became 200 of 200: stronger) and the rig of `cache_run.rs` (`SKIP`, `put-unless`: setup), both named in the report; I found no weakened assertion. No test covers `.git`, an ignored file, a nested repository or a failed task after the clean (B5, B6, N15).

### Docs against the code

N1 (replay order), N2 (a printed secret lives in the store), N8 (`attempts` 0 with `ok`) and the deviation (clean start) are in `docs/cache.md`, `docs/run.md` and the schema, and each is true as far as I tested. N2's "directories 0700, blobs 0400" is true. The false or missing statements: `.git is skipped` (B5); the clean start says nothing of ignored files, nested repositories or what a failed task leaves (B6, N15); `docs/run.md` still says "A task that is not a hit runs as it always did" two sentences after "starts from a clean tree" (N16).

## macOS and Windows

Still no job runs them (`ci.yml` and `nightly.yml` matrices are commented out), so the `#[cfg(not(unix))]` restore, the rename over an existing name (Windows does not replace), case-insensitive collisions (two recorded names that differ by case: the renames of the second phase overwrite one another with no error on a case-insensitive file system, a silent loss of one file) and Unicode normalisation are unverified. The mission does not require CI there.

## Notebook candidates (non-blocking)

Open from round 1:

- N4 (partly): the part about a tracked file, an input and the whole project is closed by the fix; the rest (untracked, ignored, nested repository, `.git`) is B5 and B6.
- N5: closed (the limits section now says an undeclared write is not stored or restored and points at `--observe`).
- N6: closed in the docs (the limits section says a store inside the repository is not refused); but see N18.
- N7: open. A run waits up to 10 minutes for the exclusive store lock without a word; `docs/cache.md` does not mention the wait.
- N11: open. `fs::remove_dir(&full).ok()` (`restore.rs:204`, a directory that cannot be removed is silent, which is how a rename failure later shows up) and `write_last(...).ok()` (`run/cache.rs:557`).
- N12: open, pre-existing: `deny.toml:177` unmatched wrapper `codebase-run`; `cargo doc -D warnings` fails on `confined.rs:215` as the report says.
- N1, N2, N3, N8, N9, N10: closed (checked above; N10 by the staging plus the documented last-step limit).

New:

- N13. A failed write to the working tree (ENOSPC, a read-only target) comes out of `copy_to` as `BlobError::Io` and is treated like a corrupt blob: `Refusal::Blob(digest, _)` calls `discard(&key, Some(digest))` (`run/cache.rs:495`), so a disk-full condition deletes a good record and its blob (and the record of another project that shares the blob), with a CBK-0606 "the bytes ... do not match" style message. Only a `Missing` or `Corrupt` error should discard; an `Io` error of the destination should keep the record. Cache loss only, no data loss.
- N14. A process killed during the staging of a restore leaves `.codebase-restore-<pid>-<n>` files (up to a whole output file each) in the output directory. When the outputs glob matches them (`out/**`) the next clean removes them; for `out/d/f*` three of them stayed after a later hit and show in `git status`. Clean `.codebase-restore-*` in the directories the restore writes in, before staging.
- N15. A cacheable task that fails or is interrupted after the clean leaves the output directory as the task left it (the previous good build is gone, with `kill -9` the directory does not exist). `docs/cache.md` documents the incremental tool but not this; say it beside the deviation.
- N16. `docs/run.md` line 218 contradicts itself ("starts from a clean tree" then "runs as it always did").
- N17. `.locks/store.lock` is created 0666 under umask 000 (inside a 0700 directory); restored directories take the umask like `mkdir` (0777 under umask 000). Neither is exploitable here; the doc says only that the store's directories and blobs are private.
- N18. An output pattern that starts inside the store (`/.home/**` with `CODEBASE_HOME` in the repository) makes a hit delete the store it just read from; an uncacheable reason for outputs that cover the store directory is the same guard as B5.
- N19. Case-insensitive collisions and rename over an existing name on macOS and Windows: no test, no CI; one of two colliding names is silently replaced.
- N20. The repository's `tests/` has no check for a start inside `.git`, a nested repository, an ignored file, or the state left by a failed or interrupted cached task; add them with B5 and B6.

## Round count

This is round 2 of 3. If B5 and B6 are fixed by the same coder, a round 3 reviewer is the last; a third not-valid verdict sets the mission `blocked` for the owner.
