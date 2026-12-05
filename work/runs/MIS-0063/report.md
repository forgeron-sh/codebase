# MIS-0063 report (coder)

Branch `claude/project-thread-6a0evb`. Contract by the thread. No pull request opened by the coder (the thread does it).

## What was built

- J1: `.github/workflows/scope.sh` takes a run B only when every `check (...)` job and the `checks-report` job (when the run has one) concluded `success` and at least one `check (...)` job exists. The rejection line names the jobs that were not `success`. `docs/ci.md` says it.
- J2: `xtask/tests/corpus_workflow.rs` refuses, from the proof step of `replay` on, any line that runs `chmod`, `chown`, `chgrp`, `setfacl` or `install` with a mode (also under a path, after `sudo`, or as `--mode`), unless the line is one of the two committed ones (`COMMITTED_AFTER_PROOF`). The case rule on keys no longer applies to the variable names under `env:` (the `env:` block is tracked by its column). `xtask corpus --check-report` works out the soak again with `report::soak` and refuses a report whose stated `soak` differs (`Soak` now derives `PartialEq`); a report without a `soak` still gets the computed one. `docs/corpus.md` says all three.
- J3: `xtask/tests/release_workflow.rs` refuses `$'`, `@P`, `printf -v`, `test`/`[` with `-v` or a numeric operator, any `set` but `set -euo pipefail`, and a `gh release create` whose collapsed text is not the committed one (`COMMITTED_CREATE`). `docs/release.md` says it.
- J4: NB-0100 answered and set `fixed`; NB-0103 N5, NB-0112 N1 N6 N8, NB-0113 N1 N3 marked fixed with the test named; NB-0103 N6 to N9 left open with the reason; the mission's leftovers in `NB-0117-mis-0063-leftovers.md`; INI-0010 Log line and the flow-log row.

## NB-0100 measure (J4)

Wall time of the `check (ubuntu-24.04)` job of full `pull_request` runs of `ci.yml`, from `gh api repos/forgeron-sh/codebase/actions/runs/<id>/jobs` (`started_at` to `completed_at`): run 47527180033 3 min 25 s, run 47523186960 3 min 36 s, run 47529144183 4 min 14 s. All under the 5 minute threshold of the note: option A stays (DEC-0065). Close to the threshold for the last run, noted in NB-0117 N6.

## Milestones to checks

| Id | Check |
| --- | --- |
| J1 | `xtask/tests/scope.rs`: `a_run_with_a_red_checks_report_is_not_a_b` (failure, cancelled, skipped, timed_out), `a_run_with_a_green_checks_report_is_a_b`, `a_run_without_a_checks_report_job_is_still_a_b`; `cargo test -p xtask --test scope` (27 pass) |
| J2 | `xtask/tests/corpus_workflow.rs`: `a_permission_change_after_the_proof_fails` (nine commands, a widened committed command, the committed file passes), `an_env_variable_named_like_a_keyword_is_accepted_but_a_key_is_not` (`PATH`, `NAME`, `ID`, `RUN` accepted under `env:`, refused as keys, `RUN` after an `env:` block refused); `xtask/tests/corpus.rs`: `check_report_reads_a_report_and_refuses_one_the_schema_does_not_allow` (forged `counts`, reworded reasons: exit 2); 27 and 8 pass |
| J3 | `xtask/tests/release_workflow.rs`: `publish_refuses_the_constructs_a_line_scan_cannot_read` (14 scripts including the NB-0113 N1 examples, committed forms accepted), `publish_creates_the_release_only_as_the_committed_workflow_does` (`--repo other/repo`, `--draft`, an added option, an added file, another tag, a create with fewer arguments); 20 pass |
| J4 | `cargo run -p codebase --locked -- check` (see the end of this report) |

## New tests that fail on the old code

Each tests commit precedes its code commit, and the targeted test run on the tests commit failed as follows: J1 `a_run_with_a_red_checks_report_is_not_a_b` (the other two J1 tests pass on the old code, as intended: they pin the cases that must stay accepted); J2 both `corpus_workflow` tests and the extended `check_report_...` test; J3 both new tests. For J3 the checker and its tests share one file, so the tests commit adds only the tests to the old checker.

## Decided where the contract left room

- The number NB-0116 was taken on `main` by MIS-0062 while this mission ran: the leftovers note is `NB-0117`.
- `gh release create` is compared as the collapsed command text with a constant in the test file, not parsed.
- NB-0100 keeps its existing TOML front matter and gets `status = "fixed"` (the question is answered; option B is not built).
- `docs/ci.md` had a conflict with MIS-0062's new section on rebase: both kept, the `scope` paragraph first.

## Not done

Nothing of the contract. NB-0103 N6 to N9, NB-0112 N3 to N5, N7, N9 and NB-0113 N2, N4 stay open as the contract says.

## Final checks

`cargo fmt --all` clean, `cargo clippy --workspace --all-targets --locked -- -D warnings` clean, `cargo run -p codebase --locked -- check` 0 errors, 0 warnings. Targeted tests run: `scope`, `corpus_workflow`, `corpus`, `release_workflow` (all pass).
