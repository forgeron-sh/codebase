# MIS-0055 review, round 3 (reviewer, full lane)

Reviewed sha: `d1707ee` (branch `claude/optimistic-ptolemy-frzxhv`; fix round 2 is `6790b53` tests, `7d285ed` code, `d1707ee` docs, on top of `a33099f`). Round 3 of 3, the last allowed. I am a fresh reviewer: every finding below was reproduced by me with the real binary (`target/debug/codebase` of this sha, built in my own `CARGO_TARGET_DIR=/tmp/rv3-target`) on real git repositories created outside the repository, with sentinel files (ignored and untracked) planted before each run.

## Verdict: not valid

B5 (`.git`) and the clean-start deletion of B6 are fixed for every shape that reaches the guard through the written pattern. The new rule ("outputs must start with a literal directory") is checked on the pattern as written, not as resolved, and one `..` step walks around it. The data loss of B6 is reproduced again, unchanged, by writing `dist/../**/*.js` instead of `**/*.js`. One blocking finding (B7), reproduced 8 ways. After 3 rounds the mission is set `blocked` and the owner decides (`work/prompts/reviewer-full.md`, step 7).

| Id | Blocking finding | Milestone or rule |
| --- | --- | --- |
| B7 | The wildcard-start refusal tests the first component of the pattern as written (`refusal`, `crates/codebase/src/cache/outputs.rs`, the `body.split('/').next()` test), but the walk, the clean start and the hit use the pattern after `join` has resolved `.` and `..` (`resolved`, `literal_start`). A pattern that starts with a literal component and climbs out of it again is accepted and then walks from the project directory or from the repository root with a wildcard first component. The only guards left are the tracked-file check and the input check, so a repository with no tracked file the pattern matches loses every untracked or ignored file it matches, silently, on the first miss and again on every hit. This is B6 with one extra step. | J3 ("nothing outside the outputs is deleted"), DEC-0063 1, `docs/cache.md` "Outputs" (what a pattern may start with) |

Reproduction (project `packages/a`, task `outputs = [<pattern>, "out/**"]`, `codebase run packages/a#build --cache`, two runs, `.gitignore` holds `node_modules/`, `secret*`, `ignored*`; sentinels untracked or ignored; `.git` and the git history checked unchanged each time). Result is "cache status, files that disappeared":

| Pattern | Status | Deleted (not written by the task) |
| --- | --- | --- |
| `dist/../*.txt` | miss then hit | `packages/a/notes.txt` |
| `./dist/../*.txt`, `dist/./../*.txt`, `.//*.txt` | miss then hit | `packages/a/notes.txt` |
| `dist/../**/*.js` | miss then hit | `packages/a/ignored.js`, `packages/a/secret.js`, `packages/a/node_modules/x/f.js` |
| `dist/../../../**/*.js` (resolves to `**/*.js` at the root) | miss then hit | the same three, plus `node_modules/y/f.js`, `secret.js` and `packages/b/secret.js` (another project's ignored file) |
| `dist/../../../**/node_modules/**` | miss then hit | `node_modules/y/f.js` and `packages/a/node_modules/x/f.js` |

The same patterns written as `**/*.js`, `*.txt`, `./*.txt`, `/./*.txt`, `?/**`, `d*/**` are refused ("outputs must start with a literal directory ..."); `//*.txt`, `{dist,src}/**`, `[ds]*/**` and a backslash are refused as unreadable; `dist/../**`, `dist/../../../**` and `.//**` are refused as covering the whole project. So the guard works on the spelling, not on the meaning. Cause and fix, not mine to make: `refusal` must test the first component of `resolved(project_dir, pattern)` (the repository-relative pattern) and refuse when `literal_start` of it is empty, which is the exact condition under which `starts` falls back to `.` (the walk of the whole repository). One test per row above, in `cache_run::outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing`, which today lists only six spellings (`**/*.js`, `*.txt`, `.*`, `**/node_modules/**`, `*`, `**/.env`).

## What I attacked and what held

All with the real binary, one fresh repository per row. "Intact" means every sentinel, the `.git` directory (sha256 of every file under `.git` before and after) and the history are unchanged.

### `.git`, the store, nested repositories, links

| Attack | Result |
| --- | --- |
| `/.git/**`, `/.git/hooks/*`, `/.git/config`, `dist/../.git/**`, `dist/../../../.git/**`, `dist/../../../.git/hooks/*`, `.//.git/**` | uncacheable ("its outputs are inside `.git`"), `.git` intact |
| `dist/../../../.g*/**`, `dist/../../../.*`, `dist/../../../*`, `dist/../../../*/**` (wildcard start reaching `.git` through `..`) | uncacheable only because the repository tracks `.gitignore` ("cover the tracked file"); in a repository with no tracked match the walk would start at the root. The walk itself skips `.git` at every depth (`visit`: `in_git`, `name == ".git"`). I did not find a path to `.git`; B7 is the only way to reach the root walk. |
| `dist` is a symbolic link to `../../src`, to a directory outside the repository, to `../../.git` (outputs `dist/**`) | the link itself is removed and replaced by what the task writes, or a miss records it; targets intact (`src`, the outside victim, `.git`) |
| `dist` is a link to `src` with outputs `dist/x/**` (link among the ancestors) | miss with "its outputs could not be cleaned before the run" (CBK-0608 path), `src` intact |
| `dist` tracked directory with a tracked file inside (`git add -f`) | uncacheable ("cover the tracked file `packages/a/dist/tracked.txt`") |
| nested repository `packages/a/dist/nest` with uncommitted `work.txt`, outputs `dist/**`, a miss then a hit | `work.txt` and the nested `.git` intact, only `dist/u.txt` removed |
| nested "repository" that is a `.git` FILE (`gitdir: ...`, as a worktree or submodule has) in `dist/wt` | skipped like a directory, `work.txt` intact |
| `.GIT`, `.git ` (trailing space), `.git.` as plain directories under `dist/**` and as `/.GIT/**`, `/.git /**`, `/.git./**` | on this (case-sensitive Linux) file system they are plain names and are cached and deleted as such; `.git` untouched. See N21 for the file systems where they are not plain names. |
| store inside the repository (`CODEBASE_HOME=<repo>/.home`): `/.home/**`, `/.home/cache/ac/**`, `/.home/cache/cas/sha256/**`, `/.home/cache`, `/.home/*/**`, `x/../../../.home/cache/**`, `./../../.home/cache/**`, `/.home/./cache/**`, `/.home//cache/**` | all uncacheable ("are, or hold, the directory of the cache store"), store intact. `x/../.home/cache/**` (project-relative, so `packages/a/.home`) is a different directory and is cached, correctly. |
| outputs `out/**` and `sub/out/**` of two projects, one nested in the other (`packages/a` and `packages/a/sub`) | both uncacheable ("its outputs overlap those of ..."), the user's `sub/out/precious.txt` kept |
| `dist/../../../src/**`, `/src/**`, `../../src/**` (another directory with a tracked file), `/../src/**`, `../../../..` forms | uncacheable (tracked file, or unreadable), `src` intact |
| literal files `/.env`, `/notes.txt`, `/packages/a/notes.txt`, `dist/../../../notes.txt` | cached and the file is deleted and restored, as `docs/cache.md` says ("a literal file at the project root is allowed ... do not name a file you keep by hand"). The docs tell the truth here. |
| `dist//**`, `dist/`, `/dist/**` vs `dist/**` | all the same walk (`packages/a/dist` or `dist`), no surprise |

### Forged records

A real record of `outputs = ["/dist/**"]` (a path of 12 bytes, `dist/res.txt`), rewritten in place in `ac/` to a path of the same length, then the task run again with the cache on:

| Forged path | Result |
| --- | --- |
| `dist/n/f.txt` where `dist/n` is a nested repository created after the record was stored | CBK-0607 "in `.git`, in the store or in a nested repository: a restore never writes there", record removed, task runs, nested `.git` intact |
| `dist/.git/xy`, `dist/../.git`, `dist//res.tx` | CBK-0607 "not a path a restore may write", record removed, the task runs, `.git` intact (hooks and fsck unchanged) |
| `dist/.GIT/xy` | restored as a plain directory on Linux (not `.git` here) |

The capture, the clean start and the removal of stale files before a hit all go through `TaskOutputs::walk` (`stale` for the last two, `capture` for the first); I read the three call sites and the one `visit`, and the behaviour above (nested work kept on a miss, on a clean start and on a hit) matches. `shielded` is used by `apply`, `valid_path` by `plan` and `capture`.

### Failure midway, and the earlier rounds' repros

| Check | Result |
| --- | --- |
| Read-only output directory as user `nobody` (`dist` 0555 with a stale file, a record to restore) | CBK-0607 "cannot be made: Permission denied", CBK-0605 "cannot be removed", the stale file is still there, the task runs and is not stored, no `.codebase-restore-*` left |
| Corrupt blob of the right size (B1, B2): a byte flipped, a stale file in `dist` | run 1: one CBK-0606, the stale file is gone only after the clean start, the tree has the 200 files; runs 2 and 3 are hits with no warning |
| 50 rounds, two git worktrees, one `CODEBASE_HOME`, a task writing 200 files, two simultaneous cold runs then two simultaneous hits | no failure, no warning, equal trees of 200 files every round |
| 60 rounds of `kill -9` at a random point (0 to 80 ms) of a hit, then a run | exit 0, 200 files, no warning, no `.codebase-restore-*` left, in every round |
| Store permissions under `umask 000` | directories 0700, blobs 0400, records and the lock 0600 (the lock is 0666 no longer: N17 closed) |
| Cache off | the diff `a33099f..d1707ee` touches `run/process.rs` only inside the `Restore::Hit` arm and nothing else on the path of a run without the cache; every `run_*`, `observe_*`, `broker_*` golden passes in the workspace run. I did not rebuild the base binary this round (round 2 compared byte for byte on the fixtures; the path did not change). |

## Docs against the code

`docs/cache.md` ("Outputs", lines 115 to 119 and the rows at 100 to 102) states the rule correctly for what it covers: `.git` at any depth, the store, nested repositories, a literal directory, the literal file at the root allowed with a warning to the user, the limit of a failed task (line 170), the owner-only store, the leftovers. The statement "an outputs pattern must start with a literal directory" is false for the spellings of B7 (it is the pattern after resolution that does not). `docs/run.md` no longer contradicts itself (N16 closed). Two statements are true but incomplete (N22 below).

## Tests first, and the new checks on the old code

`6790b53` (tests of round 2) compiles on its own against the previous code; `cargo nextest run -p codebase --test cache_run` there: 38 run, 31 pass, 7 fail (`outputs_inside_git_are_never_cached_and_git_is_never_touched`, `outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing`, `a_literal_directory_still_works_and_a_nested_repository_inside_it_is_left_alone`, `outputs_inside_the_store_are_never_cached_and_the_store_survives`, `a_write_that_fails_in_the_tree_keeps_the_good_record_and_blob`, `a_temporary_name_left_by_a_killed_restore_is_removed_and_never_captured`, `nothing_the_cache_makes_is_open_to_others_under_a_umask_of_zero`). The new tests fail on the old code; the code commit `7d285ed` turns them green.

One existing test changed after its commit, named in the report: `outputs_that_cover_a_tracked_file_an_input_or_the_project_are_never_cached` expects the word "literal directory" instead of "project" for `**` and `/**`. The status (`uncacheable`) and the check that nothing is deleted are unchanged: the reason text moved, no assertion on behaviour was weakened. Note that the "whole project" reason is now reached only through spellings like `dist/../**`.

Library code of the diff `a33099f..d1707ee` in `crates/codebase/src` and `crates/codebase-cache/src`: no `unwrap`, `expect`, `panic!`, `unreachable!`, `unsafe`, indexing or `[..]` slice added (`unwrap_or`, `unwrap_or_default` only). No dependency added: `Cargo.lock`, every `Cargo.toml` and `deny.toml` unchanged since round 1. `examples/` unchanged. No decision edited.

## Commands (own `CARGO_TARGET_DIR=/tmp/rv3-target`, `CARGO_PROFILE_DEV_DEBUG=0`, sha `d1707ee`; no CI run cited)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1811 run, 1811 passed, 11 skipped, 124.2 s |
| `cargo xtask shop --check` | clean |
| `codebase check` | 0 errors, 0 warnings, 1 info (the delegate rule is not evaluated) |
| `codebase check --strict --delegates` with `/tmp/gl` on the PATH | 0 errors, 0 warnings, 0 infos |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (the warning at `deny.toml:177`, unmatched wrapper `codebase-run`, is old: N12) |
| `cargo xtask lint-selftest` | passed |

Repeated 5 times in a row (nextest wall time): `cache_worktrees` (5 tests) 2.94, 3.13, 2.93, 2.85, 2.80 s; `codebase-cache --test store` (29 tests) 2.10, 1.78, 1.72, 1.75, 1.71 s; `cache_run` (38 tests) 1.90, 1.67, 1.63, 2.14, 2.22 s. All green. (The round 2 gitleaks run was not repeated: no file with a secret changed.)

## Round 1 and 2 findings, re-verified

| Id | Result |
| --- | --- |
| B1, B2, B3, B4 | still fixed (corrupt blob repro above, stale file before the first run, no `[..]`) |
| B5 `.git` | fixed for every pattern I wrote that resolves into `.git`, the forged records, and the walk |
| B6 clean start deletes untracked or ignored files | fixed for the spellings the guard recognises; reopened by B7 |

## Notebook candidates (non-blocking)

Open from earlier rounds:

- N7: a run waits up to 10 minutes for the exclusive store lock without a word; `docs/cache.md` does not say so.
- N12: pre-existing, `deny.toml:177` unmatched wrapper `codebase-run`; `cargo doc -D warnings` fails on `confined.rs:215`.
- N19: case-insensitive collisions and rename over an existing name on macOS and Windows: no test, no CI; one of two colliding recorded names is silently replaced.
- N20: partly closed (the tests for `.git`, nested repositories, an ignored file, a failed task, leftovers exist now); add the B7 spellings.
- Closed this round: N4, N11 (a directory that cannot be removed is an error; a failed `last/` write is a warning), N13 (`Refusal::of_blob`), N14 (leftovers swept and never captured), N15 (documented), N16, N17 (lock 0600), N18 (store inside the repository).

New:

- N21. The `.git` test is a byte comparison with the name `.git` (`in_git`, `visit`, `shielded`, `valid_path`). On a case-insensitive or Windows file system `/.GIT/**`, `/.git /**`, `/.git./**`, `GIT~1` name the real `.git`, and `guard` looks for `<component>/.git`, not for the component itself. I could not test this: this host has no case-insensitive file system (ext4 casefold and tmpfs casefold are not mountable here) and no job runs macOS or Windows. Not reproduced, so non-blocking; but it is the B5 class (the history of the repository), and `docs/cache.md` supports a Windows platform id. Compare with `eq_ignore_ascii_case`, trim trailing dots and spaces, and add a short-name check, or refuse an outputs component that `same_file` resolves to the `.git` directory.
- N22. The rule is on the first component only, and the docs let a reader think a literal directory is safe. `/packages/a/*.txt` deleted the ignored `notes.txt`, and `/packages/a/**/*.js` deleted the ignored `packages/a/secret.js`, `ignored.js` and `packages/a/node_modules/x/f.js`, on a miss and a hit. That is a legitimate output of a project built at the root of the project, and the owner may accept it, but `docs/cache.md` line 117 gives the reason for the wildcard rule ("would delete every untracked or git-ignored file it matches (`node_modules`, an `.env.js`)") and does not say that a literal directory that is the project itself, or that holds a `node_modules`, has the same effect. Say it, or skip git-ignored `node_modules` directories in the walk.
- N23. `sweep` removes any file named `.codebase-restore-*` older than ten minutes in the directories a restore writes in, whether the cache made it or not. The name is unlikely, the directory is one of the task's outputs; say it in the limits.

## Round count

This is round 3 of 3. The verdict is not valid with one blocking finding (B7), a one-line class of fix that the coder can make in `refusal` (test the resolved pattern) with a test per spelling above. Under `work/prompts/reviewer-full.md`, step 7, the mission is set `blocked` and the owner decides: accept B7 as a known limit written in `docs/cache.md` (the rule is "first component of the resolved pattern"), or authorise one more fix round.
