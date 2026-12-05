# Review of MIS-0015, light lane (T1)

Filed by the orchestrator from the reviewer's final message (the reviewer's session cannot write report files). Reviewed at detached `4f07317`, own worktree, `CARGO_TARGET_DIR=/tmp/target-review-0015`.

## Verdict: valid

No blocking finding. Two points need the owner's acknowledgement because they deviate from the contract text (findings 1 and 3). The reviewer does not block on them: the first cannot be met as written, and the second is outside the contract's own list of refusals.

## Commands

| Command | Result |
| --- | --- |
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 540 run, 538 passed, 2 failed, 7 skipped. The 2 failures are `xtask::j2` `cargo_deny_check_passes` and `lint_selftest_passes`, because `cargo deny` was missing |
| after installing cargo-deny 0.21.0 outside the repo and re-running `cargo nextest run -p xtask --locked` | 4 passed, including both j2 tests: the full run is 540 passed, 0 failed, 7 skipped |

Not run: macOS and Windows (CI only).

## Milestones

| Id | Covering check, as read | Holds |
| --- | --- | --- |
| J1 | `crates/codebase/tests/update_continue.rs`: the state file against its schema and the two conflicts, the second `update` refused naming the flags, the marker with file and line, the `README.md` edit, the untracked file, the finish, a broken rule with the path in `allowed`, the `=======` heading underline, `status-pending.json` and `status-none.json`; a test checks that the committed schemas equal the generated ones | yes |
| J2 | `update_abort.rs`: `--abort` after the stop, after a partial resolution and after a `--continue` that failed on a finding, with an empty `git status --porcelain` and file hashes compared; the no-pending exit 1, the sidecar, determinism against `tests/expect/update/state.json` | yes, except the literal `<policy>`-only clause (finding 1) |

## What the reviewer tried to break

All runs used the built binary on a copy of the J1 setup, built outside the repo.

- Edit or delete a file the update wrote but did not conflict (`SUPPORT.md`, `AGENTS.md`): `--continue` exits 1 with `CBK-0422` naming each file. Held.
- Markers left: CRLF-ended markers are still found, with file and line (held); an index-staged resolution finishes with exit 0 and leaves the index unstaged (held); indented markers are not detected and `--continue` exits 0 (accepted, the contract says "starts with").
- Key conflict (`tools.toml`) left untouched while `POLICY.md` is resolved: `--continue` exits 0 with the file as the update wrote it; `--status --json` lists that conflict right up to the finish (finding 3).
- A user commit made mid-update, then `--abort`: exits 0 and restores the 7 paths to the start commit's content, but HEAD stays on the user's commit so `git status --porcelain` is not empty (` M POLICY.md`). The last line of the output tells the user ("Not part of the update, left as they are"). Outside the contract's stated case, but the "status is empty afterwards" guarantee does not hold here.
- Run from a subdirectory: `update --status` prints `No update in progress.` with exit 0 and `--abort` exits 1 with `CBK-0420`, consistent with `update` and `check`, which also use `current_dir()` as the root.

## Findings

None blocks.

1. **State file differs from the contract. Owner to acknowledge.** `tests/expect/update/state.json` is compared after replacing `<policy>`, plus `start` replaced by `<start>`, plus the hash of `codebase.toml` in the answers. The lock and `codebase.toml` embed the policy's absolute path (`source = "git:/tmp/rv1/policy//layers/base@v1.0.0"`), so the start commit and that hash cannot be equal across machines with only a `<policy>` replacement: the contract line cannot be met as written. The test still asserts `start` equals `HEAD`. Where: `crates/codebase/tests/support/pending.rs`, `normalised_state`. The owner should accept the deviation or reword J2.
2. **MIS-0012 test edit: not a weakening.** `update_cli::a_conflict_leaves_markers_and_the_bookkeeping_untouched` (`crates/codebase/tests/update_cli.rs`, around line 159) now expects `conflict.txt` plus the new hint line. It is still an exact whole-output comparison, stricter than a contains check, the contract requires the new final line, and the change was committed in the tests commit 27ebeeb and named in the report.
3. **Key conflict leaves no marker. Contradicts the intent of DEC-0044.** `crates/codebase/src/pending.rs` `unresolved()` only looks for markers and sidecars, so a `keys` conflict cannot be told apart from a resolved one and `--continue` accepts the file as written while `--status` still lists the conflict. The contract's refusal conditions name only markers and sidecars, so this follows the contract, but "Codebase decides the update is finished" is weak for key conflicts. No J1 check covers it. Owner decision needed, for example record the written hash of the key conflict and require a change, or an explicit acknowledgement.
4. **Error codes.** `CBK-0419` to `CBK-0424` are defined in `crates/codebase-update/src/state.rs` (`codes`); the registry for `CBK-0400` to `CBK-0418` is `crates/codebase-template/src/error.rs`. MIS-0013 touches both crates and its contract says only "a dedicated `CBK-04xx`": its coder will most likely take 0419. Listed in the MIS-0015 Log as the contract asks. Fix at merge, or move the codes into the registry.

## Process checks

- Tests committed before the code: 27ebeeb and 6abc11f before af64851. One exception: `af64851` adds `the_committed_schemas_are_the_generated_ones` to `update_continue.rs` (+26 lines), additive and nothing weakened, but not named in the report as a test changed after its commit. The `policy-title` fixture was moved from `cli/` to `pending/` in 6abc11f.
- No decision or mission contract edited: the mission diff is status `ready` to `review` and a Log line.
- No dependency added beyond `schemars`, `serde` and `serde_json` to `codebase-update`, already workspace dependencies at pinned versions. `Cargo.lock` gains those three entries; the root `Cargo.lock` is outside `touches`, but the change is mechanical.
- Every other touched file is inside `touches`, apart from `work/`. `examples/` unchanged. No secret pattern in the diff.

## Not re-verified from the coder's list

- J1 and J2 tests passing 3 times in a row: the reviewer ran once, and they passed.
- macOS and Windows behaviour, and the Windows line-ending stop condition.
- That a unit test of `State::allow` covers the growth: the reviewer saw `findings_widen_what_is_allowed` (state.rs:445) but did not read its body.

## Notebook candidates

- `--abort` should refuse, or warn before acting, when HEAD is no longer the start commit.
- `--status` from a subdirectory says `No update in progress.` with exit 0; consider resolving the repository root for all update commands.
- The `CBK-0422` fix text ("delete a new one") is wrong when the user deleted a file the update created (`SUPPORT.md`): it should say to restore it.
- Key conflicts: add a check (finding 3).
- Code registry split between `codebase-template/src/error.rs` and `codebase-update/src/state.rs` (finding 4).
- `--abort` leaves empty directories created by the update; invisible to git, but "every file has its bytes" does not cover it.
