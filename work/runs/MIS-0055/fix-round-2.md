# MIS-0055 fix round 2 (coder)

Merged `origin/claude/optimistic-ptolemy-frzxhv` first. Tests were committed failing before the code (`6790b53`, then `7d285ed`); each commit compiles. No new dependency, no `unwrap`, `expect`, `panic`, indexing or `[..]` slice added to `src/`.

## The rule (B5, B6): one function, three users

`TaskOutputs::walk` is the only way the capture of a miss, the clean start and the stale removal of a hit list paths, and it skips, at every depth: a path with a `.git` component, a path inside the store directory, and a directory below the root that holds its own `.git` (a nested repository). `TaskOutputs::shielded` applies the same rule to the paths of a record (`apply` refuses a record that names one, CBK-0607), and `valid_path` refuses a `.git` component anywhere.

`TaskOutputs::guard` makes a task `uncacheable`, with a reason, when a pattern starts inside `.git`, inside or around the store, or inside a nested repository, and `refusal` does the same for a pattern whose first component has a wildcard ("outputs must start with a literal directory so that a hit never deletes files it does not own"). A literal file at the root (`/.env`) stays allowed, as decided. A pattern over a tracked file, an input or the whole project stays uncacheable (round 1).

| Finding | Check |
| --- | --- |
| B5 `/.git/**`, `/.git/hooks/*`, `/.git/config`, `/packages/a/.git/**`, `.git/**` | `cache_run::outputs_inside_git_are_never_cached_and_git_is_never_touched` (two runs each, `.git` intact, no record) and `restore::tests::a_record_that_names_a_path_in_a_git_directory_is_refused` |
| B6 `**/*.js`, `*.txt`, `.*`, `**/node_modules/**`, `*`, `**/.env` | `cache_run::outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing` (ignored `node_modules` js, `.env.js`, `notes.txt`, `.env`, and an uncommitted edit in a nested repository all survive) |
| `dist/**` works, a nested repository inside it is skipped | `cache_run::a_literal_directory_still_works_and_a_nested_repository_inside_it_is_left_alone` (not recorded, not deleted by a miss or a hit) |
| N15 a failed task after the clean | `cache_run::a_failed_task_leaves_what_it_wrote_after_the_clean_start` pins it; said in `docs/cache.md` limits |
| N18 outputs in the store | `cache_run::outputs_inside_the_store_are_never_cached_and_the_store_survives` (`CODEBASE_HOME` inside the repository) |
| N13 a failed write is not a corrupt blob | `Refusal::of_blob` discards only for `Missing` and `Corrupt`; `cache_run::a_write_that_fails_in_the_tree_keeps_the_good_record_and_blob` (debug-only hook `CODEBASE_TEST_RESTORE_FAIL=write`: CBK-0605, record and blob kept, next run a hit) |
| N14 leftovers | capture never records `.codebase-restore-*`; a restore sweeps those older than ten minutes in the directories it writes in; `cache_run::a_temporary_name_left_by_a_killed_restore_is_removed_and_never_captured` |
| N17 | the lock is created 0600, a restored directory 0755 masked by the umask: `cache_run::nothing_the_cache_makes_is_open_to_others_under_a_umask_of_zero` |
| N11 | a directory that cannot be removed is an error (CBK-0605) unless it is gone or still holds what the outputs do not cover; a failed `last/` write is a warning with its code |
| N16 | `docs/run.md` no longer says "runs as it always did" after "starts from a clean tree" |
| Docs | `docs/cache.md`: the exact rule, the limits (a failed task leaves its partial outputs, the owner-only store, CBK-0605 for a failed write); the docs test checks the new words |

Changed after their commit: `cache_run.rs` (the round 1 case words `project` and `root` now expect "literal directory", since `**` and `/**` start with a wildcard).

## Gate (own `CARGO_TARGET_DIR`, since removed)

`cargo fmt --check` clean; `clippy --workspace --all-targets -D warnings` clean; `nextest run --workspace --locked` 1811 passed, 11 skipped after the last edit; `store`, `cache_worktrees`, `cache_run` 3 more runs green; `codebase check` 0 errors, 0 warnings, 1 info; `cargo xtask lint-selftest` passed; `cargo xtask shop --check` clean; gitleaks no leaks.

Not checked: macOS and Windows (case collisions, rename over an existing name, the `#[cfg(not(unix))]` code); a nested repository created after a record was stored is skipped by the walk but its `.git` is only looked for on disk, as at the walk. A failed `last/` write has no test.
