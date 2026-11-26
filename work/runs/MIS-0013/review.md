# Review of MIS-0013, round 1 (full lane, T2), commit cf406a4

Filed by the orchestrator from the reviewer's final message (the reviewer's session cannot write report files). Own worktree, `CARGO_TARGET_DIR=/tmp/target-review-0013`.

## Verdict: valid, with one owner decision to settle before merge

Nothing breaks a milestone check or an `AGENTS.md` rule, and every attack on the invariants held. The owner decision is the J2 wording (judgement 1). The mission's own Stop-when clause covers it, so the status should have been `blocked` instead of `review`.

Findings that need action, none blocking: (1) the J2 wording "with the merged content" cannot hold for a moved managed file whose text changes upstream, an owner decision; (2) `CBK-0419` and `CBK-0420` clash with the MIS-0015 branch, renumber at merge; (3) `move` and `rename_project` lose the executable bit, documented in the report but not in `docs/migrations.md`.

## Commands

- `cargo fmt --check`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0, no warning.
- `cargo nextest run --workspace --locked`: 538 run, 538 passed, 7 skipped, including `xtask::j2 cargo_deny_check_passes` and `xtask::shop a_fresh_generation_equals_the_committed_examples`. `cargo-nextest` and `cargo-deny` were already installed.
- The two J1/J2 test binaries together (19 tests), 5 runs in a row: 19 of 19 each time, 1.04 to 1.18 s. The mission names no differential or concurrency test.
- Each tests commit compiles alone and fails against the old code: `d2ed54b` 13 of 13 J1 checks fail; `6b700c2` 4 of 5 J2 checks fail (the `command` check already passes because the layer refuses the step when loaded); the final J2 file (6 tests) against `0061a46`: 6 of 6 fail, including the symlink test. For the symlink test and the `command`-through-`update` test, added with the code, this is "fails on old code", not red-before-code evidence.
- Rules: no dependency or `Cargo.toml` change; no `unwrap`, `expect`, `panic!`, `unsafe` or indexing in the new library files; no secret in the diff; decisions and `design/` untouched; the mission file changed only in `status` and `Log`.

## Milestone table

| Line | Covering check | Judgement |
| --- | --- | --- |
| J1 every fixture, byte for byte | `crates/codebase-update/tests/migrations.rs` `every_fixture_gives_its_after_tree_byte_for_byte`: 18 fixtures, and `cases()` fails if an operation has none | holds |
| J1 second application changes nothing | `applying_a_migration_to_its_own_result_changes_nothing`, `a_step_that_changes_nothing_is_not_reported_and_one_that_does_is` | holds; checked that it can fail (mutations) |
| J1 refusals: absolute, `..`, `.git/`, `command` (code), unknown key (line), `move` onto a different file | `a_path_outside_the_repository...`, `a_command_step_is_refused_with_its_own_code...`, `an_unknown_key_is_an_error_with_its_line`, `a_move_onto_an_existing_different_file_cannot_apply` | holds |
| J1 selection `old < X.Y.Z <= new`, `from`, order | `selection_runs_the_migrations_between_the_versions_in_order` and 2 others | holds |
| J2 phases, key set, stdout equals `migrations.txt`, `check` exits 0 | `migrations_run_in_their_phases_and_the_update_checks_out` | holds for the fixture; "merged content" only proven for the identical case (judgement 1) |
| J2 `--dry-run` prints the same lines and writes nothing | `the_dry_run_prints_the_migrated_lines_and_writes_nothing` | holds |
| J2 a migration that cannot apply: exit 1, file named, hashes unchanged | `a_migration_that_cannot_apply_stops_the_update_before_anything_is_written`, with and without `--dry-run` | holds |

## What the reviewer tried to break

Built binary at cf406a4, real files and real git repositories under `/tmp/atk`.

- Paths in a `move` target, refused with `CBK-0400` when the layer is resolved, exit 1, tree hash unchanged: `../x`, `/etc/x`, `a/../../x`, `.git/hooks/pre-commit`, `.GIT/x`, `.codebase/update/state.json`, `a\b`, `.git`, `./a`, `a//b`, `C:/x`, `a/.git/x`.
- `command` step (`run = "touch /tmp/PWNED"`): `CBK-0419` with file and line; nothing executed; tree unchanged.
- Unknown key at the top level and in a step: `CBK-0400` at the right line. An `id` that differs from the file name is refused too.
- Symlinks in the user's repository: a link on the path of `move`, `toml_set`, `replace_regex` or `delete` is refused with `CBK-0420`, for a link to an outside file or directory, before- and after-phase steps, and a link to a managed file; nothing written outside the repository. In the layer, a symlink as a migration file, or in `files/`, is silently ignored (finding F5).
- `move` onto an existing different file, and `rename_project` onto an existing directory: `CBK-0420`, tree unchanged.
- Failing migration among several (a `before` that moves and deletes, an `after` that succeeds, an `after` that fails): exit 1, hashes unchanged, `--dry-run` also exits 1.
- Selection bounds: `v1.0.0` not run, `v1.10.0` run, `v2.0.0` run, `v2.0.1` not run; `from = ">=1.0.0,<1.0.0"` and `">1.0.0"` skipped; `from = "=1.0.0"` run; `from = "1.0.0"` without a comparator gives `CBK-0400`. In this scenario `update` exited 1 after migration `c` deleted `tools.toml`; the reviewer did not isolate the cause.
- Dirty tree: `CBK-0414` for a tracked edit and for an untracked file at the move target; nothing changed.
- `replace_regex` whose pattern matches its replacement (`Notes` to `Notes Notes`): the first update gives `Notes Notes.`, the next says `Up to date` because the version range does not select it again. Not refused at resolve time; only the documentation and the fixture test cover it. Acceptable under the contract.
- `rename_project` through `update` (no command-level test): directory and `[project]` record renamed, file hashes re-prefixed, `codebase check` exits 0, the next update says `Up to date`. Stale line: `kept tools/lint/README.md (seeded: ...)` for a path that no longer exists (cosmetic).
- Mode bits: a `move` of an executable script loses the executable bit (`bin/run.sh` becomes `-rw-r--r--`), git shows a delete plus an untracked file. The coder lists the limit; `docs/migrations.md` does not.
- Conflicts plus an `after` step: with a conflict on `tools.toml` and an `after` `toml_set`, the update exits 1, the `after` effect is written to disk, the lock stays at v1, the tree is dirty and a second `update` gives `CBK-0414`. Recovery depends on MIS-0015's `--continue` and `--abort`; not checked whether they restore a before-phase move. Not tested: an `after` `toml_set` into a managed TOML file holding line-merge markers, which by the report and the code would stop the whole update with `CBK-0420` and write nothing, leaving the conflict unresolvable by hand.
- Mutation testing in a scratch worktree, each mutant killed by the J1 file: `set_toml_key` without its no-op shortcut; `move` with `from` absent reporting a change; `replace_text` always reporting a change; upper bound `<` instead of `<=`; lower bound `<=` instead of `<`; `from` ignored; `move` allowed to overwrite a different file; `delete` always reporting a change.

## The seven judgements

1. **J2 wording "merged content" for a renamed managed file: owner decision.** The coder is right. Reproduced: v2 changes the moved file's text, the user never edited it, and the update gives `conflict docs/OLD.md (added on both sides, with different content)`. This hits a user who never edited the file, the common case of "rename plus text change". No data is lost; the user's text sits in the "yours" side. `design/04` §5.2 applied literally gives this behaviour, and the design's own example (`.github/SUPPORT.md` to `SUPPORT.md`) is ambiguous; "no special case" in the contract conflicts with "merged content" in J2. The committed J2 check proves only "the moved file equals the layer's render", true for the fixture where v1 and v2 text are identical. `a_moved_managed_file_edited_locally_is_a_conflict_at_its_new_path` and `docs/migrations.md` pin and disclose the behaviour. The owner picks one: narrow J2 to "the same content as the layer", or move the `O` entry along with the file (a design change to §5.2). The Stop-when clause applies.
2. **`CBK-0420` symlink guard, not in the contract: acceptable.** A safe addition, confirmed working, consistent with "a step that cannot apply". The guard lives in the `codebase` binary (`DiskFiles::check`), not in `run`; the `Files::check` default is permissive, and `Migration` and `Step` have public fields with `run` not re-validating paths, so a library caller can bypass path validation. Only `Layer`-loaded migrations reach `run` in the binary. Notebook item.
3. **`migrations.txt` corrected in the J2 code commit: not weakened.** Only the guessed line `kept docs/OLD.md (yours, unchanged upstream)` was removed: `w == n` is `unchanged` and prints nothing, as in every other update. Sibling assertions untouched; the test still compares stdout to the whole file. The "again" step now commits first (`update` needs a clean tree), which is setup only. Still a disclosed process deviation.
4. **Tests added with the code, not in the tests commit.** Both are real tests that fail on the old code. The symlink test cannot fail without the guard; the `command` test already passed in the tests commit because the layer loader refuses it. Disclosed process deviation, non-blocking.
5. **Files outside `touches`.** `codebase.lock` and `examples/{shop,shop-rust}/codebase.lock` changed only in the `tree = "sha256:..."` lines, the hashes of the three `layers/*/migrations/README.md` files the mission requires to change. `a_fresh_generation_equals_the_committed_examples` passes. Unavoidable; record that `touches` omits them.
6. **`after` runs even when conflicts remain.** A deliberate choice, documented in the report, the contract is silent. Observed: the `after` edit is written next to conflicted files and the lock stays at the old version; it works when the `after` step touches another file. The risk is the managed-TOML-with-markers dead end above. Needs an owner ruling. Notebook item.
7. **Error code collision with MIS-0015: confirmed, two exact clashes.**

   | Code | MIS-0013 (`crates/codebase-template/src/error.rs`) | MIS-0015 (`crates/codebase-update/src/state.rs`) |
   | --- | --- | --- |
   | `CBK-0419` | `MIGRATION_COMMAND` | `PENDING` |
   | `CBK-0420` | `MIGRATION_STEP` | `NO_UPDATE` |
   | `CBK-0421` to `CBK-0424` | not used | `UNRESOLVED`, `OUTSIDE`, `STATE`, `RESTORE` |

   Only `CBK-0419` and `CBK-0420` clash. The MIS-0013 tests assert the literal strings, and both docs URLs `docs.codebase.invalid/e/CBK-04xx` would point two errors at one page. Whichever branch merges second renumbers (for example MIS-0013 to `0425` and `0426`, tests included); better, move MIS-0015's codes into the `codebase-template` registry. The branches were not merged.

## Findings

- **F1, owner decision, merge-blocking until ruled, not a code defect** (judgement 1). Files: `crates/codebase-update/src/migrate.rs` (the move acts on the tree only), `docs/migrations.md` lines 128-131, the J2 line of `work/missions/MIS-0013-migrations.md`.
- **F2, non-blocking:** code clash, `crates/codebase-template/src/error.rs` lines 54 and 56.
- **F3, non-blocking:** `crates/codebase/src/update.rs` `apply` and `write_file`: a `move` or `rename_project` rewrites the file and drops the executable bit. Document it in `docs/migrations.md` or fix it later.
- **F4, non-blocking, cosmetic:** after `rename_project`, `update` prints `kept tools/lint/README.md (seeded: ...)` for the old path.
- **F5, non-blocking:** a symlink inside `migrations/` or `files/` of a layer is silently ignored, contradicting "any other file is an error" in `docs/migrations.md` line 23. Probably the layer reader's general rule for symlinks. Safe.

## Notebook candidates

- Add the J2 check for the unedited moved file whose text changes upstream: the fixture should have different text in v2, and pin whatever the owner decides.
- Add a command-level fixture for `rename_project`, `json_set` and `replace_regex`; the coder admits there is none.
- Defence in depth: validate paths again in `run` or `Tree::write`, or make `Step` and `Migration` fields private.
- Reconcile `update` having already written `before` moves and `after` edits next to conflicts with MIS-0015's `--continue` and `--abort`; test a `toml_set` into a managed TOML file that holds diff3 markers.
- Keep the executable bit on `move`; list the symlink-in-moved-directory skip in `docs/migrations.md`.
- `design/12-roadmap.md` says MIS-0013 is `T1`; the mission says `T2`.
- Nothing was run on macOS or Windows; the symlink test is Unix only.
