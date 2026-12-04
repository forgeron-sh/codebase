# MIS-0055 fix round 1 (coder)

Merged `origin/claude/optimistic-ptolemy-frzxhv` first. Tests were committed failing before their code (`f962e31`, `3a51d59`), each commit compiles. No new dependency, no `unwrap`, `expect`, `panic`, indexing or `[..]` slice in library code.

| Finding | Fix | Check |
| --- | --- | --- |
| B1 | `Refusal::Blob` carries the digest that failed and the run passes it to `discard`; `put` verifies a blob whose name exists and replaces one that fails (`Store::verify_blob`) | `cache_run::a_corrupt_blob_of_the_right_size_is_removed_and_the_cache_heals`, `store::a_put_replaces_a_blob_of_the_right_size_that_does_not_verify` |
| B2 | `plan` verifies every file blob before anything is touched; `apply` writes each file under a temporary name beside its target, then deletes the stale paths, then renames; a failure before the deletions takes back the directories and temporary names made | `restore::tests::plan_verifies_the_bytes_of_every_file_before_anything_is_touched`, `an_apply_that_fails_midway_leaves_the_tree_as_it_was`, `cache_run::a_corrupt_file_blob_is_never_left_in_the_tree_nor_recorded_as_valid` |
| B3 | a cacheable task that will run has the paths its outputs cover deleted first (`restore::clean`); outputs that cover a tracked file, an input, or `**`/`/**` are `uncacheable` with a reason and nothing is deleted or restored | `cache_run::a_stale_file_before_the_first_run_is_neither_recorded_nor_restored`, `outputs_that_cover_a_tracked_file_an_input_or_the_project_are_never_cached` |
| B4 | `hex.get(..12)`; no other `[..]` slice in the diff of `src/` | grep of the diff |
| N1 | docs say the interleaving is not kept | `cache_run::the_documents_say_what_a_replay_and_a_hit_do_not_keep` |
| N2 | docs: a printed secret lives in the store; directories 0700, blobs 0400 | `store::the_store_is_the_owners_whatever_the_umask`, `cache_run::a_restore_keeps_the_umask_and_the_store_is_private` |
| N3 | files restored with `mode(0o644)` under the umask, plus `x` where `r` for an executable; never setuid or world-writable | `cache_run::a_restore_keeps_the_umask_and_the_store_is_private` (umask 077 and 022) |
| N8 | `attempts` documented in the type, `schema/codebase-run-1.json` and `docs/run.md` | same docs test |
| N9 | the chaos test uses a seed of its own for `BlobRenamed` children and asserts 200 of 200 killed | `store::two_hundred_children_killed_at_a_stage_leave_a_sound_store` (5 runs) |
| N10 | covered by B2's staging; a failure in the last step (deleted files cannot come back) is said in `docs/cache.md` | docs |

Deviation logged in the mission Log and `docs/cache.md` (B3): a miss no longer runs exactly as without the cache; an incremental tool loses the state it keeps in its outputs for a cached task.

Changed after commit: `cache_run.rs` (`SKIP` marker in the rig, new fixture action `put-unless`), `store.rs` chaos assertion (now exactly 200).

Gate on my own `CARGO_TARGET_DIR`: `cargo fmt --check` clean; `clippy --workspace --all-targets -D warnings` clean; `nextest run --workspace --locked` 1802 passed, 11 skipped; `store`, `cache_worktrees`, `cache_run` 5 times green; `xtask shop --check` silent; gitleaks (`/tmp/gl/gitleaks detect --no-git`) no leaks.

Not checked: macOS and Windows (rename over an existing name, case-insensitive collisions, the `#[cfg(not(unix))]` code). The read-only store test is skipped as root.
