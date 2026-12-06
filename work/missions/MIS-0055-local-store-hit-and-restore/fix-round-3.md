# MIS-0055 fix round 3 (coder)

Merged `origin/claude/optimistic-ptolemy-frzxhv` first. Tests were committed before the code.

## B7: one normalised form

`refusal` now judges `resolved(project_dir, pattern)`, the same string the walk uses (`.`, `..`, `//` and a leading `/` resolved). The first component of the resolved pattern, taken from the project for a project pattern and from the repository root for a rooted or climbing one, must have no wildcard. The `.git` start rule uses the same resolved form. A pattern that climbs above the root stays unreadable. `/packages/a/*.txt` stays allowed (literal directory), `dist/../*.txt`, `./dist/../*.txt`, `dist/./../*.txt`, `.//*.txt`, `dist/../**/*.js`, `dist/../../../**/*.js`, `dist/../../../**/node_modules/**` (and `.g*/**`, `*`) are refused.

## N22: node_modules

The shared walk (capture, clean start, hit stale removal) skips any directory named `node_modules` unless a pattern's literal start goes through it. Documented in `docs/cache.md`, with the plain statement that a literal directory that is the project (`/packages/a/*.txt`) deletes the ignored files it matches and that outputs should name a build directory.

## N21: names of .git

`is_git_name`: trailing dots and spaces ignored, ASCII case-insensitive, `GIT~1` too. Used by `in_git` (refusal, `shielded`, `valid_path`) and by the walk.

## N23, N7

`docs/cache.md` says `sweep` removes `.codebase-restore-*` older than ten minutes in the output directories, whoever made them. A run waiting more than 2 s for the store lock prints one line on stderr (`Store::lock_shared_noticing`, called from `Cache::open`); documented.

## Tests (crates/codebase/tests/cache_run.rs)

- `outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing`: 15 spellings, two runs each, every sentinel and `.git` (all files but the index) byte-identical.
- `another_spelling_of_git_is_git_and_node_modules_under_a_build_directory_stays`: `.GIT`, `.git `, `.git.` as plain directories (skipped inside `dist/**`, uncacheable when a pattern starts there); a `node_modules` under `dist` survives a miss and a hit and is not recorded.
- `a_run_that_waits_for_the_store_lock_says_so`: exactly one line.
- No existing test was changed after its commit.

## Gate

fmt, clippy `-D warnings`, full nextest (1813 passed, 11 skipped, run after the code and docs; afterwards only a type alias in a test, then `codebase` and `codebase-cache` three more times, 781 passed each), `codebase check` (0 errors, 0 warnings), `cargo xtask lint-selftest`, `cargo xtask shop --check`, gitleaks (no leaks). No `unwrap`, `expect`, `panic`, indexing or str slice added in library code. No new dependency. Not pushed.
