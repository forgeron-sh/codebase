# MIS-0064 review (reviewer)

**Verdict: valid.** No blocking finding.

## CI cited

`ci` run 47531444116 on ab86e07 (head): job `check (ubuntu-24.04)` success, 2075 tests run, 2075 passed, 11 skipped (fmt, clippy and workspace tests are in that job). `scope`, `action`, `checks-report` and the `check / ...` fan jobs are green.

## New tests, run by name here

- `cargo test -p codebase-rules --test bounds`: 12 passed.
- `cargo test -p codebase-report`: 8 + 4 + 12 + 12 + 27 passed, 0 failed.
- `cargo test -p codebase --test run_checks --test run_string_checks --test step_rules --test cel_bounds`: 18, 5, 8 and 3 passed (includes `a_step_behind_skipped_steps_names_the_failed_step`, `a_matches_error_prints_no_unicode_escape_...`).
- `cargo test -p codebase --bin codebase the_tracker`: `the_tracker_takes_4000_chained_steps_in_under_two_seconds` passed.

## Milestones

| Id | Check read | Verdict |
| --- | --- | --- |
| K1 | `codebase-rules/tests/bounds.rs`: text at both bounds on a 2 MiB thread (the parse runs on its own 32 MiB thread, `PARSE_STACK_BYTES`), 40 `!`, 33-level ternary get the bound's message; `step_rules.rs` newline escape and `an_undeclared_process_variable_never_reaches_when`. All can fail (coder replayed them on 7738e43). | true |
| K2 | `codebase-report/tests/steps.rs` (chain fmt/lint/test, escapes `&` `#` `~` `@` `https://`), `run_checks.rs`, `run_string_checks.rs::a_mixed_run_lists_its_workflows_in_the_order_of_the_targets`. | true |
| K3 | `codebase-report/tests/steps.rs` (CJK, emoji, combining, rows), `run_checks.rs::a_live_block_never_has_more_lines_than_the_rows_minus_one`, tracker 4000 test (coder: 7.0 s on the old code, so it fails before). | true |
| K4 | `report_md_to_a_write_only_file_gets_the_table` runs as uid 65534 when root; coder replayed on e7fcf23 and it fails there as root. I did not replay this (I am not root-checked here; the claim is the coder's, the CI runner is not root). | true, replay not re-run by me |

## What I tried to break

Scratch crate `/tmp/rv64` (outside the repository), path dependency on `codebase-report`: 300 random plans of 1 to 150 instances (random needs, failures, ids with CJK, emoji, combining marks, `www.`, `#`, `&~@`, `https://`, table characters, an ESC sequence), `frame_rows` for rows in {0,1,2,3,5,24,200} and widths in {1,2,5,20,80}, colour on and off: never more lines than `rows`. `markdown` of the same: every `https://`, `@`, `~` in a table row is preceded by a backslash. Nothing broke. I read the 25 ms throttle in `process.rs::draw` (plans over 100 instances; `force`, `wait` and `finish` draw the change left over): a change is never lost, only delayed by at most one tick. I did not drive it with a real terminal.

## Rules and scope

Tests committed first (418c21a, a0d35b4), code after (8061ece, 87e85ea, 801561d); the two test fixes are named in the report. Files touched by the mission commits are inside `touches` (`crates/codebase-plan/src/` for the `as_written` change, docs plan/run/ci, notebook). `main.rs` untouched, no dependency added, no `unsafe`, no schema change, no decision or contract edited. The merge of main brings other missions' files, not this mission's.

## Notebook candidates

1. `codebase-report/src/steps.rs` `escape_md`: a leading `#` is escaped only at a word start; `+`, `-`, `1.` at the start of a cell are not (a table cell is not a block start, so harmless today). Note only.
2. The throttle (100 instances, 25 ms) has no test of its own; the only check is that small plans still draw every change. A test with 101 instances that ends on the final state would pin it.
3. K1 N7/N2 measurements: the 4 axes x 64 timing was taken in a scratch edit at the plan level, not on the `codebase` binary in release; N2's 7000 versus 2187 is unresolved.
4. NB-0118 N1 (`crates/codebase-run/src/text.rs`) still says `needs step lint, which was skipped`, outside `touches`.
