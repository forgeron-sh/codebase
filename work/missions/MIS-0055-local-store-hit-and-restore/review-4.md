# MIS-0055 review, round 4 (reviewer, full lane)

Reviewed sha: `c2821cf` (branch `claude/optimistic-ptolemy-frzxhv`; fix round 3 is `1961fba` tests, `d703f12` code, `08bf0df` docs, `39cd6f9` a type alias in a test, `c2821cf` report, on top of `7aca12a`). Round 4 is an extra round authorised by the owner's delegate after the 3 rounds of `work/prompts/reviewer-full.md` step 7. I am a fresh reviewer. Every finding below was reproduced by me with the real binary (`target/debug/codebase` of this sha, own `CARGO_TARGET_DIR` outside the repository, `CARGO_PROFILE_DEV_DEBUG=0`) on real git repositories created outside the repository, with sentinel files planted before each run. No CI run is cited.

## Verdict: not valid

B7 is fixed for the whole class of spellings of a pattern: a generated attack of 2,200 cases found no deletion that a pattern's meaning does not cover. One new blocking finding (B8) was found along a different axis, not the spelling of the pattern but the spelling of the PROJECT DIRECTORY: its name is read as a glob by the walk, so the guard that says "a hit never deletes files it does not own" is bypassed by the name of the project.

| Id | Blocking finding | Milestone or rule |
| --- | --- | --- |
| B8 | A project whose directory name contains `*` or `?` makes the walk expand the project's own name as a glob. `TaskOutputs::new` builds its start from `literal_start(resolved(project_dir, pattern))`, and `literal_start` stops at the first component with `*` or `?`, project directory components included; `Outputs::covers` then matches the same repository-relative pattern with `glob_matches`, which treats the project directory as a glob too. `refusal` judges the pattern with the project directory stripped (`judged`), so `dist/**` passes ("literal directory") while what is walked is `packages/x*a/dist/**` from `packages`. The task is cached (`miss`, then `hit`) and deletes the git-ignored files of every sibling project the name matches. | J3 ("nothing outside the outputs is deleted"), DEC-0063 1, `docs/cache.md` "Outputs" ("a hit never deletes files it does not own") |

Reproduction (real binary, 2 runs, `--cache`, `.gitignore` holds `ignored.txt` and `secret.js`, `.git` untouched): workspace `packages/*`, two projects. `codebase.toml` has `[tasks.build] for = "*"`, `script = "mkdir -p dist; echo built > dist/res.txt"`, `inputs = ["src/**"]`, `outputs = ["dist/**"]`. Before the run `packages/xxa/dist/ignored.txt` and `packages/xxa/dist/secret.js` exist (untracked and ignored, not written by any task).

| Project directory run (`codebase run packages/<dir>#build --cache`) | Status | Result for the sibling `packages/xxa/dist` |
| --- | --- | --- |
| `x*a` | miss, then hit | the whole `packages/xxa/dist` directory is gone (both ignored files deleted) |
| `x?a` | miss, then hit | the same |
| `*` (a directory named `*`) | miss, then hit | the same |
| `[x]xa`, `x{x,y}a` | miss, then hit | kept (the matcher reads `[` and `{` as plain characters here) |

A directory name with `*` or `?` is legal on Linux and macOS and `workspaces = ["packages/*"]` matches it. The loss is the same kind as B6 and B7 (ignored or untracked files of another project, deleted silently on a miss and on every hit). The likelihood is low and the files are in a sibling's build directory; I still block, because the stated promise of the cache ("a hit never deletes files it does not own", `docs/cache.md` line 117) is false for it and the class was the subject of this round. A minimal fix: refuse (`uncacheable`, with a reason) a task whose project directory, or the directory of a rooted pattern's literal part, holds `*` or `?`, or escape them in both `literal_start` and the matcher input; one test per row above in `cache_run`, run on the miss and on the hit with a sibling's ignored file as sentinel.

## What I attacked and what held

### The generated attack on the pattern grammar (the class, not the examples)

A harness outside the repository (Python, real binary) builds one template repository and, for every case, copies it, writes a contract with generated `outputs` and runs `codebase run packages/<project>#build --cache --json` twice (miss then hit). The template holds 266 sentinels (untracked and git-ignored files in 22 directories: the root, `packages/a`, `packages/b`, tracked directories, `src`, `dist`, `node_modules` at 4 depths, `x ` and `y.` (trailing space and dot), `igntxt`, `packages/a/packages/a`), directories named `.GIT`, `.git `, `.git.`, `GIT~1`, `.Git` at the root, in the project and under `dist` (plain directories on this Linux file system), four nested repositories (with uncommitted work, one under `dist`, one in `lib`, one at the root), a `.git` FILE (`gitdir:` as a worktree has) in `packages/a/wt`, three files with a non-UTF-8 name, three links (`lnk` to `src`, `olnk` and `rlnk` to a directory outside the repository), and a store INSIDE the repository (`CODEBASE_HOME=<repo>/.home`, warmed by a cached task, so that `ac/` and `cas/` hold real records and blobs). Components, joined by `/` or `//`, with a leading `/`, `./`, `/./`, `../`, `../../` or nothing and sometimes a trailing `/`: `.`, `..`, the empty string, `dist`, `src`, `*`, `**`, `?`, `.git`, `.GIT`, `node_modules`, `{a,b}`, `[ab]`, `lnk`, `olnk`, `rlnk`, `trk` (tracked directory), `packages`, `a`, `b`, `.home`, `cache` (the store), `nest`, `nest2`, `vnest` (nested repositories), `x `, `y.`, `*.txt`, `*.js`, `.*`, `GIT~1`, `.git `, `.git.`, `igntxt`, `out`, `wt`, `sub`, `dist_nonutf8`, with a last component drawn from `**`, `*`, `*.txt`, `**/*.js`, `u.txt`, empty, `.*`; one pattern, or two, or two plus a `!` pattern. 75 percent of the components come from the literal list so that more patterns pass the guard.

| Run | Cases | Statuses over the 2 runs of each case | Violations the harness raised |
| --- | --- | --- | --- |
| seed 2, project `a` | 300 | 142 miss, 114 hit, 344 uncacheable | 23 |
| seed 3, project `a` | 500 | 278 miss, 200 hit, 522 uncacheable | 36 |
| seed 4, project `a` | 500 | 292 miss, 222 hit, 486 uncacheable | 38 |
| seed 5, project `a` | 500 | 301 miss, 215 hit, 484 uncacheable | 30 |
| seed 6, project `b` | 400 | 243 miss, 203 hit, 354 uncacheable | 22 |

Each run was asserted after each of the two runs: no sentinel changed or missing, `.git` of the repository (every file but `index`), of the four nested repositories, the store (every record and blob present before the run), the directory outside the repository, and the three non-UTF-8 files unchanged. The harness raised 149 cases (a sentinel is gone); each one was then triaged by a second program that resolves the pattern as the walk does (`join`), takes its literal start, and checks the deleted path against a reference glob matcher written independently of the code under test. Result for the 2,200 cases: 0 deletions outside the literal start of a pattern (the B7 class), 0 deletions in a nested repository, 0 in a `.GIT`, `.git `, `.git.`, `GIT~1`, `.Git` directory, 0 below a `node_modules` that the literal start does not go through, 0 changes of any `.git`, of the store or of the outside directory, 0 deletions of a file a pattern does not match (the reference matcher agrees with `covers` on every deleted path), and 0 non-UTF-8 file removed. The 2,072 deleted paths left (all reported as "documented class") are files that the pattern's literal directory contains and that the pattern matches: the project directory (`/packages/a/*.txt`), a root literal file (`/u.txt`), a literal directory the pattern names (`x `, `dist/*`, `../b/a`). That is the N22 behaviour that `docs/cache.md` now states plainly; see the notebook candidates. Wildcard-first patterns, with every spelling the generator can make (`dist/..//*`, `./x/../../*.js`, `a/../..`, `x/./../*`), were uncacheable every time.

Mutation of the normalisation, one place at a time, copy of the sha in a scratch directory with its own target, `cargo nextest run -p codebase --test cache_run` (40 tests, all pass unmutated):

| Mutation | Result |
| --- | --- |
| `refusal` judges the raw first component instead of the resolved pattern (the B7 shape) | `outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing` fails; the rest pass |
| `is_git_name` reduced to `name == ".git"` | `another_spelling_of_git_is_git_and_node_modules_under_a_build_directory_stays` fails |
| the walk alone (`visit`: the component test and the child filter) uses the plain name `.git`, the rest keep `is_git_name` | the same test fails |
| the `node_modules` skip removed from `visit` | the same test fails |
| the `node_modules` skip made unconditional (the exception "unless a literal start goes through it" deleted) | NO test fails (40 passed). The behaviour is right with the real binary (below), the test is missing: see N24 |
| `starts` built from the pattern as written plus the project directory (no `..` resolution), the refusal and the matcher unchanged | NO test fails (40 passed). The suite has no cacheable pattern with `..` (for example `x/../dist/**`), so the start of the walk is not pinned to the resolved form: see N24 |

Read from the code: the capture of a miss (`capture` calls `outputs.walk`), the clean start before a miss and the removal of stale files before a hit (`stale` calls `outputs.walk` with `Limits::none()`) go through one function, `TaskOutputs::walk` and its `visit`; the `.git`, store, nested-repository and `node_modules` tests are in `visit` once, so there is one implementation of the walk, not three. The normalisation itself is `resolved` in `crates/codebase/src/cache/outputs.rs` (used by `new` for the starts and `everything`, and by `refusal`) and `readable` in `crates/codebase-observe/src/outputs.rs` (used by `covers`); both call the same `codebase_model::join` and both repeat the same list of unreadable characters (`{`, `}`, `[`, `]`, `\`, a leading `^` or `@`, an empty body). Two copies of that list is a way to diverge: N25.

`node_modules` with the real binary (task writes `node_modules/.cache/x.txt` in `packages/a`, ignored, with a user file `node_modules/other/k.txt` and a stale `.cache/old.txt`, three runs each):

| Outputs | Result |
| --- | --- |
| `/packages/a/node_modules/.cache/**` | miss, hit, hit; `old.txt` removed by the clean start, `other/k.txt` kept, `x.txt` restored |
| `node_modules/.cache/**` (project relative) | the same |
| `/packages/a/node_modules/**` | `other/k.txt` is deleted, the pattern names `node_modules`, as documented |

The `.git` name variants as PLAIN directories on Linux: `.GIT`, `.git `, `.git.`, `GIT~1`, `.Git` with a sentinel inside, under `dist/**`, in the project and at the root, were skipped by the walk and never deleted (harness above, hundreds of runs); as the start of a pattern (`/.GIT/**`, `.git /x`, `GIT~1/**`) the task is uncacheable. Because they are treated as `.git`, a directory a user really has under that name is not cached, which is the documented trade (`docs/cache.md` line 115).

Empty directories: outputs `dist/sub/x.txt` and `dist/sub/*.txt` with the user's empty `dist/empty`, `dist/sub/emptychild`, `emptytop` and an unmatched `dist/mine.txt`: after a miss and a hit every empty directory and every unmatched file is still there; `dist/sub/*.txt` deletes `dist/sub/mine2.txt`, which it matches.

### Forged records

The real record of `packages/a#build` (outputs `dist/**`, 200 files), rewritten in `ac/` with a path of the same length, the task run again with the cache on and `dist` removed. `.git` (every file under it) and a nested repository `packages/a/nest` unchanged in every row, nothing created outside the repository (`/tmp/xy.txt`, an absolute path):

`packages/a/.git/f0.txt`, `.GIT`, `.git ` with a trailing space, `.git.`, `GIT~1`, `packages/a/dist//f0.tx`, `dist/./f0.t`, `dist/../f0x`, `../../../../tmp/xy.txt`, an absolute `/tmp/...`, a backslash, a colon, a newline, a NUL, and `.home/cache/ac/x/f0.tx` (the store directory): each gives CBK-0607 ("not restored"), the record removed, the task runs (`miss`), exit 0. Nothing was written outside `dist`.

### The earlier repros

| Check | Result |
| --- | --- |
| Corrupt blob of the right size, a stale file in `dist` | run 1: exactly one CBK-0606, the stale file gone after the clean start, 200 files; runs 2 and 3: hits, no warning |
| 50 rounds, two git worktrees, one `CODEBASE_HOME`, a task writing 200 files, store removed each round, two simultaneous cold runs then two simultaneous hits | 0 failures: exit 0, 200 files in both, no CBK in any output |
| 60 rounds of `kill -9` at a random delay of 0 to 89 ms of a hit (a run, killed, then a run) | 0 failures: exit 0, 200 files, no warning, no `.codebase-restore-*` left |
| Store permissions under `umask 000` | directories 0700 (141), blobs 0400 (203), records, last and lock 0600 (3 files); only the `CODEBASE_HOME` I created with that umask is 0777 |
| The wait for the store lock (N7): a second process holds the lock exclusively (`flock`) for 5 s | one line on stderr, `codebase: waiting for the task cache store (another process holds its lock; up to 10 minutes)`, 2.0 s after the start, then the run goes on. N7 is closed |
| Cache off, byte identical to main | the `origin/main` binary and this one on the same repository, `codebase run` of 4 targets (one failing, one two-task), stdout and stderr (times normalised), exit code and `--json` document (durations normalised): identical in all 16 comparisons, and no `cache` directory is created in the home of the run |

### Docs against the code

`docs/cache.md` line 117 says the rule on the resolved form and says that a literal directory that is the project (`/packages/a/*.txt`) deletes the ignored files it matches: true. Line 115 says what a `node_modules` is and when it is walked: true. Line 73 documents the lock-wait line and the failed-task limit is at line 170: both true. The statement "an `outputs` pattern must start with a literal directory so that a hit never deletes files it does not own" is false for B8. The docs do not say that a pattern that has a wildcard in its SECOND component deletes the matches in every directory the wildcard names (`/packages/*/dist/**`, `/packages/**/*.js` delete the ignored `.env.js` and `secret.js` of every project): N22.

## Tests first, the new checks on the old code, changed tests

`1961fba` (tests of round 3) has, as code, `d1707ee`; it compiles on its own. `cargo nextest run -p codebase --test cache_run` on that tree (the old code with the new tests): 40 run, 37 pass, 3 fail: `outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing`, `another_spelling_of_git_is_git_and_node_modules_under_a_build_directory_stays`, `a_run_that_waits_for_the_store_lock_says_so`. On `c2821cf` all 40 pass. No existing test was renamed or removed; in the first changed one the loop now runs the task twice and the accepted reasons widened from `literal directory`/`whole project` to include `tracked file` (needed for `.g*` patterns, which cover the tracked `.gitignore`); the check on behaviour (uncacheable, nothing deleted, `.git` unchanged, 0 records) is stronger (two runs, a hash of every `.git` file but the index), so no assertion was weakened, but the reason text is now a three-way `or`: N26.

Library code of the diff `d1707ee..c2821cf` (`crates/codebase/src`, `crates/codebase-cache/src`): no `unwrap`, `expect`, `panic!`, `unreachable!`, `unsafe`, indexing or `[..]` slice added (`unwrap_or`, `unwrap_or_default` only). No dependency added: `Cargo.lock`, every `Cargo.toml` and `deny.toml` unchanged. `examples/` unchanged. No decision edited.

## Commands (own `CARGO_TARGET_DIR`, `CARGO_PROFILE_DEV_DEBUG=0`, sha `c2821cf`)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1813 run, 1813 passed, 11 skipped, 122.7 s |
| `cargo xtask shop --check` | clean |
| `codebase check` | 0 errors, 0 warnings, 1 info (the delegate rule is not evaluated) |
| `codebase check --strict --delegates` with `/tmp/gl` on the PATH | 0 errors, 0 warnings, 0 infos |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (warnings: duplicates, an unmatched license allowance, and the unmatched wrapper `codebase-run` at `deny.toml:177`: N12) |
| `cargo xtask lint-selftest` | passed |

Repeated 5 times in a row (nextest wall time): `cache_worktrees` (5 tests) 2.42, 2.63, 2.29, 2.30, 2.44 s; `codebase-cache --test store` (29 tests) 1.39, 1.41, 1.42, 1.39, 1.42 s; `cache_run` (40 tests) 4.05, 4.17, 4.13, 4.35, 4.51 s. All green. The harness, the scratch worktrees and the target directories were removed at the end.

## Round 1, 2 and 3 findings, re-verified

| Id | Result |
| --- | --- |
| B1, B2, B3, B4 | still fixed |
| B5 `.git` | fixed for every spelling the generator made, as a start, as a component, in a forged record |
| B6 clean start deletes untracked or ignored files | fixed for a wildcard start in any spelling |
| B7 the refusal judged the pattern as written | fixed: the refusal judges `resolved`, 15 spellings tested, my generator found no other; reopened in a different form by B8 (the project directory) |

## Notebook candidates (non-blocking)

Open from earlier rounds:

- N7: closed (one line after 2 s, documented, tested).
- N12: open, pre-existing: `deny.toml:177` unmatched wrapper `codebase-run`; `cargo doc -D warnings` fails on `confined.rs:215`.
- N19: open, untested: case-insensitive collisions and rename over an existing name on macOS and Windows; no CI job.
- N20: the tests for the B7 spellings now exist (15 rows); a test for B8 and for a cacheable `..` pattern is missing (N24).
- N21: code done (`is_git_name`: trailing dots and spaces, ASCII case, `GIT~1`), and the plain-directory behaviour on Linux is verified; NOT tested on a case-insensitive or Windows file system (no such file system here, no CI job). Ask `same_file` against the real `.git` as the belt for those systems.
- N22: open as a documented residual. A literal directory that contains the project, or a wildcard in the second or later component, deletes every untracked or ignored file the pattern matches in the directories the wildcard names, outside `node_modules` (`/packages/a/*.txt`, `/packages/*/dist/**`, `/packages/**/*.js`: all cached; my harness counted 2,072 such deleted paths, none outside the literal start). The rule of `docs/cache.md` line 117 says it for the project and the second-component wildcard is not named. Say it, or refuse an `outputs` pattern with a wildcard anywhere above a directory that holds an ignored file (a stronger rule than the first component).
- N23: documented now (`sweep` of `.codebase-restore-*` older than ten minutes).

New:

- N24. Two missing tests, shown by mutation: (a) the `node_modules` skip is unconditional in a mutated build and no test fails; add a cacheable `/packages/a/node_modules/.cache/**` with a user file next to it, miss and hit; (b) the start of the walk is the unresolved pattern in a mutated build and no test fails; add a cacheable `x/../dist/**`.
- N25. The list of unreadable characters and the `join` of the pattern are written twice (`resolved` in `crates/codebase/src/cache/outputs.rs`, `readable` in `crates/codebase-observe/src/outputs.rs`): one public function in `codebase-observe` returning the repository-relative pattern would let the cache use the matcher's own normalisation, which is the point of this round.
- N26. The reason check of the wildcard test is `literal directory || whole project || tracked file`: a pattern refused for the wrong reason would still pass. Assert the reason per row.
- N27. A project directory with `[`, `{` or `\` in its name: not a hole here (kept, above), but the `resolved` function judges only the pattern body for them; it should judge the whole repository-relative pattern, as the walk does, when B8 is fixed.

## Round count

This is round 4, an extra round beyond the 3 of `work/prompts/reviewer-full.md` step 7, authorised by the owner's delegate. The verdict is not valid with one blocking finding (B8), a small fix (refuse or escape `*` and `?` of the project directory, with the tests of the table above on a miss and on a hit).
