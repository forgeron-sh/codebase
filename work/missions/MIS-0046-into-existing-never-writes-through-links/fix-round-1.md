# MIS-0046 fix round 1 (coder)

From the review at `work/runs/MIS-0046/review.md` (B1, N1, N3, N6, N7) and the Log of the mission, with `crates/codebase/src/pending.rs` and `crates/codebase/src/scaffold/` added to `touches`. Base `1b191c4`.

## Commits

| Commit | What |
| --- | --- |
| `0863e2a` | tests first: 6 integration tests in `crates/codebase/tests/write_through_links.rs`, 1 unit test in `confined.rs` |
| `95cbab1` | (1) a skipped path is not in the pending state nor a conflict (`update.rs`); one test corrected (below) |
| `e1299b9` | (2) `pending.rs` writes through `confined`; `scaffold::write_file` removed (no caller left) |
| `bb38074` | (3) and (4): `:` refused in `segments()`, the race stated in `docs/cli.md` and in the module doc of `confined.rs` |
| `8e46977` | a `type` for the fixture tuple of the new tests, for `clippy::type_complexity` |

## What changed

1. **Skipped paths are out of the pending state and out of the conflicts** (`update.rs`, `update` and `apply`).
   - The conflict count leaves out a skipped path. A conflict only on a linked path no longer stops the update: the `skipped` line is printed, nothing is written there, and the update finishes.
   - `Stop.outcomes` and `Stop.migrated` leave out the skipped paths, so `state.paths`, `state.allowed` and `state.conflicts` never name them.
   - `apply` writes no `.rej` or `.upstream` next to a skipped path.
   - `update` now requires `.codebase/update/state.json` to be writable, next to the lock, the answers and the contract, before `apply`. A committed `.codebase/update` link stops it with nothing written.
2. **`pending.rs` never writes through a link.**
   - `save` and the `.gitignore` of the state go through `confined::write_required`.
   - `--continue`, `--abort` and `--handoff` first require `.codebase/update/state.json` below real directories (`require_state_dir`), so `remove_dir_all(.codebase/update)` cannot reach outside.
   - `--continue` requires `codebase.toml`, `codebase.lock` and `.codebase/answers.toml` to be writable before it writes any of them, then writes them with `write_required`.
   - `--handoff` refuses when `.codebase/update/conflicts` is anything but a real directory or absent, or when the guide cannot be written, and writes every file with `write_required`.
   - `restore` (`--abort`) skips a path that is a link or below one, with a `skipped` line, and writes with `write_required`. The count in "Update undone: N paths" leaves out the skipped ones.
3. **Docs.** `docs/cli.md` and the module doc of `confined.rs` no longer claim that `create_new` closes the race. A parent swapped for a link between the check and the open is followed for new files too (the review measured 15 / 200 for `new`, 24 / 300 for `update`), so the guarantee holds when no other process changes the tree. `docs/cli.md` also describes the pending-state rules and says that hard links are written in place.
4. **`segments()` refuses a segment that contains `:`**: drive-relative `C:x` and alternate data streams on Windows. The rule applies on every system, so a layer behaves the same everywhere. No layer or fixture has such a name.
5. **`crates/codebase/src/scaffold/confined.rs` is a new module.** It was added in `dabd3de` as a child module of `scaffold.rs`, outside the paths `touches` listed then. The report did not say so (review N6). `crates/codebase/src/scaffold/` is now in `touches`.

## Checks first, on the code before the fix

All 6 integration tests and the unit test were run in a `git archive` of `0863e2a`, with the corrected test file copied in, its own `CARGO_TARGET_DIR`, in the scratchpad (outside the repository). Each fails on its own assertion:

| Test | Failure on the old code |
| --- | --- |
| `abort_does_not_write_through_a_link_the_update_skipped` (the reviewer's scenario: `POLICY.md` a committed link to a file outside, an unrelated conflict on `tools.toml`, then `--abort`) | the outside `POLICY.md` is replaced by the link's blob (B1) |
| `continue_does_not_count_a_skipped_link_as_changed` (same scenario, `tools.toml` resolved, then `--continue`) | false CBK-0422 on `POLICY.md` |
| `a_conflict_on_a_skipped_link_is_not_left_pending` (N7: the conflict is on the linked `POLICY.md` only) | the update stays pending on it |
| `a_skipped_path_is_not_in_the_pending_state` | `POLICY.md` is listed in `paths` |
| `a_linked_state_directory_stops_the_update_before_any_write` (`.codebase/update` a committed link to a directory outside) | `state.json` written outside |
| `continue_does_not_write_the_lock_through_a_link` (`codebase.lock` replaced by a link to a copy, between `update` and `--continue`) | the lock written through the link |
| `scaffold::confined::tests::a_segment_with_a_colon_is_refused` | `C:x`, `README.md:stream` and others accepted and written |

Old-code result: 6 of the 6 new integration tests fail, the 14 earlier ones pass, and the colon unit test fails.

## Tests changed after their commit

- `a_skipped_path_is_not_in_the_pending_state` (in `95cbab1`). In `0863e2a` it asserted that `state.json` does not contain the text `POLICY.md`. That is wrong: `pending.answers` holds the hash of every rendered file, `POLICY.md` included. The test now parses the JSON and checks `paths[].path`, `allowed`, `conflicts` and `sidecars`, and also asserts that `tools.toml` is listed. This is narrower in text but checks the same property, and it still fails on the old code (checked above).
- `linked_policy` (in `8e46977`): its return type was given a name. No assertion changed.
- In `0863e2a` the link of `a_linked_state_directory_stops_the_update_before_any_write` was corrected before the commit (`../../../outside`, which resolves from `.codebase/`). It was dangling in my first draft, so the old code failed only on `create_dir_all`.

## Commands

- `cargo fmt --all`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: no warnings. The tests commit `0863e2a` alone trips `clippy::type_complexity`; `8e46977` fixes it.
- `cargo nextest run --workspace --locked`: 1,435 run, 1,435 passed, 10 skipped. This includes MIS-0043, merged in `1b191c4`.
- `cargo nextest run -p codebase --test write_through_links`: 5 runs in a row, 20 of 20 each time.

## Functions touched in this round

- **`update.rs`:**
  - the `use codebase_update` list (`STATE_FILE`);
  - `apply` (no sidecar next to a skipped path);
  - `update`: the conflict count, the `require` list, the `Stop` passed to `write_state`.
- **`pending.rs`:**
  - imports;
  - `write_state`, `save`, the new `require_state_dir`;
  - `try_finish`, `try_handoff`, `restore` (now returns `bool`), `try_abort`.
- **`scaffold.rs`:** `write_file` removed.
- **`scaffold/confined.rs`:** module doc, `segments`, one unit test.

## Left open (NB-0090)

- Hard links.
- The check-to-open race, which needs `O_NOFOLLOW` and so a new dependency.
- No Windows runner for the junction test.
- A layer path that leaves the repository is a skip, not an error.
- NFC and NFD names collide on normalising file systems.
- Reads through links (`update`'s merge, `check`).
- A conflict on a skipped path is dropped with only the `skipped` line as its trace.
- `--abort` restores a committed link as a regular file (by reading, older than MIS-0046).
