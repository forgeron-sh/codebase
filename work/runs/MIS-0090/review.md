# MIS-0090 review (reviewer)

**Verdict: valid.** No blocking finding. One real defect found while trying to break the chain mode (non-executable foreign hook), non-blocking, in Notebook candidates.

Reviewed commit `e5602b5` on `claude/project-thread-v80ctv` (PR #77).

## CI

Workflow run `ci` id 47546274875 on sha `e5602b5b35cf4db77f5b35ffa43f6b2b7665d81b`: success. Linux job `check (ubuntu-24.04)` (job 145755569359): success, `2194 tests run: 2194 passed, 13 skipped`. Read with `gh api` (check-runs of the sha and the job log). The other check-runs are success, except `check / never`, which is skipped by design.

## New tests, run by name here

- `cargo test -p codebase --test hooks_cli`: 30 passed, 0 failed (J2, J3, J4).
- `cargo test -p codebase-contract --test hooks --test json_schema`: 10 and 5 passed.

## Milestones and the check that covers each

| Id | Covering check (read) | Can it fail? |
| --- | --- | --- |
| S1 | `work/runs/MIS-0090/s1-empty-hook.sh`, `s1-results.txt`, Log, `docs/hooks.md`: 56 ms median commit-msg, 60 to 65 ms through the dispatcher, under 300 ms | numbers recorded, script present |
| J1 | `codebase-contract/tests/hooks.rs` (built-in list, defaults, CBK-0116 naming the entry and line, `on_missing` values and refusals, unknown key, fixtures) and `json_schema.rs` (committed schema in step) | yes |
| J2 | `hooks_cli.rs`: `hook_run_commit_msg_is_commit_msg_on_the_messages_of_mis_0003`, `hook_run_pre_commit_is_check_staged` (`.env` exit 1), `pre_push_and_an_unknown_event_exit_2`, `the_steps_of_the_contract_are_the_ones_that_run`; they compare stdout, stderr and exit code with the plain command | yes |
| J3 | `install_writes_one_dispatcher...`, `install_in_a_linked_worktree...`, `install_follows_core_hooks_path_and_never_edits_it`, `install_refuses_over_a_hook_that_is_not_codebases`, `a_hook_of_another_tool_is_named_by_its_marker`, `husky_is_recognised_by_core_hooks_path`, `chain_moves_the_previous_hook_and_force_keeps_a_backup`, `running::chain_runs_the_previous_hook...`, `running::a_failing_previous_hook_keeps_its_exit_code`, `uninstall_removes_only_what_carries_the_marker`, `install_twice_changes_nothing`, `a_stale_dispatcher_is_reported_and_refreshed` | yes |
| J4 | `commit::*` (real `git commit`): conform passes, staged `.env` fails with the finding on stderr, bad message fails, `--no-verify` passes, no `codebase` warns and passes, fails under `on_missing = "fail"`, `$CODEBASE_HOME` found | yes |

Every line has a check that can fail. The J4 tests passed at once (J3 gave the whole path); the report says so, and I read them as written against the contract.

## What I tried to break (scratch repositories under /tmp, real git, debug binary)

Riskiest invariant: install and uninstall touch only what they own and put everything back byte for byte.

- Odd foreign `pre-commit` (CRLF, a NUL and a 0xFF byte, no final newline, mode 0711) in a repository whose path has a space: `install --mode chain`, a second `install --mode chain` (reported "already installed"), `uninstall`: sha256 and mode identical to the original, no leftover file. Same with `--force` run twice and uninstall: identical.
- Re-install on its own result: `install`, then `install --mode chain`, then `install --force`: hashes unchanged, no `.codebase-previous` or `.codebase-backup` created.
- Chain, with a failing previous hook: git commit fails; with a previous `commit-msg` and a bad message: fails; with a valid message: previous receives `.git/COMMIT_EDITMSG` and the commit succeeds. Holds with the space in the path.
- Foreign hooks that quote the marker text on line 2 or 3 (not at the start of a line, or without a number): classified `other`, refused, never removed by uninstall. A hook that says "husky" in a comment is named husky in the refusal (NB-0126 N4, harmless).
- `core.hooksPath = ../outside`: installed in the directory git names, `core.hooksPath` unchanged, uninstall cleans it. This is by design (Codebase installs where git says).
- A symlinked foreign hook with `--mode chain`: moved as a symlink, restored as the same symlink, the target untouched.
- Broken: a foreign hook that is not executable. Before install git ignores it ("hook was ignored because it's not set as executable") and the commit passes. After `install --mode chain` the dispatcher tests `[ -f ]` and runs it, gets `Permission denied`, and every commit fails (exit 1) until the user fixes the file. See F1.

## Rules checked

- Tests before code: J1 (`b0266bd` then `015ced0`), J2 (`c25ef44` then `80f5c92`), J3 (`bce1c74` then `4c8f028`). J4 tests came after the code and passed at once (declared). The tests fixed after their commit are named in the report and none is loosened.
- Files touched by the mission's own commits are all inside `touches` (the other paths in the branch diff come from the merge of `main`). No decision or mission contract edited (only the mission's status and Log, which the coder owns). No dependency added. `examples/` untouched. No secret in the diff. No `unwrap`, `expect`, `panic` or indexing in the new library code (only `unwrap_or*`).
- Commit `e5602b5` is titled `docs(hooks)` but also changes `crates/codebase/src/hooks.rs` (three clippy-style edits: a type alias, `entries.iter().map(entry_json)`, an or-pattern). No behaviour change and the report does not name it. Nit.

## Findings

No blocking finding.

## Notebook candidates

- **F1 (non-blocking, worth fixing soon).** `crates/codebase/src/hooks.rs:109-111`, the dispatcher text. `[ -f "$previous" ]` runs a chained hook that git itself would have ignored (not executable), so `install --mode chain` over a non-executable hook turns an inert file into a failing one and blocks every commit. Use `[ -x ]`, or have install refuse or warn when the hook it moves is not executable. Add a test in `hooks_cli.rs` `running::`.
- **F2.** `crates/codebase/src/hooks.rs:153-166`, a dispatcher written by a newer format (`v2`) is treated as ours and silently rewritten as `v1` by an older binary. Consider reporting it as foreign-or-newer.
- **F3.** `crates/codebase/src/hooks.rs:351-358`, a shared `core.hooksPath` (a global directory used by many repositories, not husky) is written without a warning, so install affects every repository using it. By design in the contract, but `install` could print that the directory is outside the repository.
- **F4.** Commit `e5602b5` mixes code edits into a docs commit (see above).
- NB-0126 N1 to N8 stand as written by the coder; N4 and N7 are the ones a user will meet first.
