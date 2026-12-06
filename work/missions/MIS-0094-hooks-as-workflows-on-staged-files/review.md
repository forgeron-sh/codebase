# MIS-0094 review (reviewer)

**Verdict: valid.** No blocking finding.

## CI

`ci` run 47564746162 on head 84301b5: conclusion success. Linux job `check (ubuntu-24.04)` completed success (scope, action, action-remote, checks-report and the `check /` fan jobs also green). Test counts were not extracted from the job log.

## New tests, run by name

`cargo test -p codebase --test hooks_cli`: 48 passed, 0 failed (own target dir, one run).

## Milestones

| Line | Covering check | Holds |
| --- | --- | --- |
| S1 | Log in the mission; `steps::a_staged_run_is_a_hit_the_second_time_and_the_key_follows_the_staged_content` | yes |
| J1 | `codebase-contract` `hook_steps`, `hooks`, `json_schema`; `codebase-rules` `when` (green in the CI run) | yes |
| J2 | `steps::a_task_step_and_a_workflow_step_run_through_the_runner_like_codebase_run`, `a_when_that_is_false_skips_the_step_and_knows_hook_and_staged`, `a_failing_step_is_exit_1_and_a_bad_step_exit_2_as_for_codebase_run`, `the_built_in_steps_and_the_list_form_are_unchanged_beside_a_task` | yes |
| J3 | `a_partially_staged_file_is_checked_as_staged_and_a_path_with_a_space_is_one_argument`, `paths_over_32_kib_run_in_chunks`, `the_snapshot_is_gone_after_success_and_after_failure`, `a_killed_hook_leaves_no_snapshot_behind` (SIGTERM), `a_whole_project_step_says_when_the_working_tree_differs_and_strict_index_ignores_it`, the S1 test | yes |
| J4 | `a_fix_of_a_file_with_no_unstaged_hunk_is_restaged_and_the_commit_holds_it`, `a_real_commit_holds_the_restaged_fix`, `a_fix_of_a_file_with_an_unstaged_hunk_fails_with_the_diff_and_writes_nothing`, `a_fixer_that_deletes_a_file_fails`, `chain_over_a_hook_that_is_not_executable_is_refused_and_nothing_moves`, `a_previous_hook_that_is_not_executable_is_not_run_by_a_real_commit`, `running::the_dispatcher_is_short_posix_sh` | yes |

## What I tried to break

Riskiest invariant: `fix = "restage"` never loses unstaged work. Scripts in `/tmp/rvs` (outside the repo), a real git repository, the built binary, a `sed` fixer.

- Three files staged with a fixable change: `sp ace.txt`, `-dash.txt`, `part.txt`. `part.txt` also had an extra unstaged line. Result: exit 1, the diff and the exact `cd ... && sh -c ...` command printed (paths quoted), and `part.txt` byte for byte equal to its pre-run copy (`cmp`). `-dash.txt` and `sp ace.txt` were not written either (status stayed `M `, not `MM`), and the index was unchanged. The fix is all or nothing.
- Same files with no unstaged hunk: exit 0, all three restaged (`git diff --cached` holds the three fixes), the dash and space names handled as one argument each.
- A staged symlink `link.txt` to a file outside the repo: refused ("is or is under a link"), target file untouched.
- A name with a space and a double quote: fixed and restaged.
- Kill during the fixer: SIGKILL leaves `.git/codebase-hook/<id>` (it cannot be trapped); SIGTERM leaves nothing. The next run sweeps stale ones (per the report). Not blocking: the mission asks for removal on exit and on a signal.

Nothing broke.

## Other checks

- Touched files all inside `touches`; `crates/codebase/src/cache/` untouched (the report explains why the key holds the staged content). No decision edited. `examples/` not touched. No new dependency in the diff (`Cargo.lock` unchanged by this mission's files as listed). No secret seen.
- The only changed MIS-0090 test (`an_entry_that_is_no_step_is_a_contract_error_for_hook_run`, CBK-0116 to CBK-0539) is named in the report.
- The mission file in the diff is the coder's own added Log and status, no contract line changed from what the launch gave.
- I could not tell from the history that every test was committed before its code: the J2 to J4 tests and code are in one commit (a8ab291). Not blocking by the rules above.

## Notebook candidates

- A SIGKILLed hook leaves a snapshot directory until the next run; say so in `docs/hooks.md` if not already.
- Test counts of the CI `check` job are not in the report; a one-line count would help the reviewer.
- The all-or-nothing behaviour of restage when one of several files has an unstaged hunk is correct but worth a line in `docs/hooks.md`.
