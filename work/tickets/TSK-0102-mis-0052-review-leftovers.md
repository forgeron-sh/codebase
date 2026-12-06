+++
id = "TSK-0102"
title = "MIS-0052 review leftovers: the live block, the edges of `--report-md` and `--checks github`, a workflow of strings"
status = "triage"
priority = ""
source = "NB-0102 (archive/notebook/NB-0102-mis-0052-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the MIS-0052 reviews (rounds 1 and 2).

- N1. Frame lines of the live block are cut by characters, not columns: a wide character in a workflow name or a task id makes a frame wrap and the redraw leaves stale lines. Count display width; make the width test assert it. **fixed (MIS-0065)**: `frame` cuts by display columns (`crates/codebase-report/src/width.rs`), `a_frame_is_cut_by_display_columns_not_by_characters` (`crates/codebase-report/tests/steps.rs`).
- N2. `--checks github` is not interruptible and has no total deadline (a hung server holds the run about 2 minutes, 49 minutes with 50 slow answers). Poll the interrupt flag between attempts and bound the whole posting. **fixed (MIS-0060)**: `a_server_that_never_answers_stops_at_the_total_deadline` and `an_interrupt_during_the_posting_stops_it` (`crates/codebase/tests/run_checks_github.rs`).
- N3. `--report-md` does not escape `&`, a leading `#`, `~` or `@`, and bare URLs auto-link (contract text only, never task output). **fixed (MIS-0065)**: `the_markdown_escapes_what_github_would_interpret_in_the_text_of_the_contract` (`crates/codebase-report/tests/steps.rs`), for the Markdown, the titles and the summaries of the check runs.
- N4. A live block taller than the terminal leaves stale copies in the scrollback (30 steps on 24 rows; a 51-instance matrix is the expected case). Cap the block to the terminal height or fall back to the transition lines. **fixed (MIS-0065)**: `a_frame_never_has_more_lines_than_the_rows_it_is_given`, `the_rows_go_to_what_is_not_done_first_then_the_last_done_and_a_line_says_how_many_more` (`crates/codebase-report/tests/steps.rs`), `a_live_block_never_has_more_lines_than_the_rows_minus_one` (`crates/codebase/tests/run_checks.rs`).
- N5. The tracker is quadratic: 1000 chained steps 1.3 s, 4000 steps 15.8 s. **fixed (MIS-0065)**: `the_tracker_takes_4000_chained_steps_in_under_two_seconds` (`crates/codebase/src/run/steps.rs`, 7.0 s on the old code, 0.02 s now), `the_model_of_4000_chained_steps_is_made_in_under_two_seconds` (`crates/codebase-report/tests/steps.rs`).
- N6. `CODEBASE_TEST_REPORT_MD_LIMIT` below the heading size writes an empty file with no "more checks not shown" row. **fixed (MIS-0060)**: `a_limit_below_the_heading_writes_the_heading_and_the_not_shown_row` (`crates/codebase/tests/run_checks.rs`).
- N7. `a_run_of_tasks_and_a_workflow_of_strings_print_what_they_printed` compares the new binary with itself: pin it with a stored golden of the old output. **fixed (MIS-0060)**: `without_the_flags_the_output_and_the_json_are_those_of_before` (`crates/codebase/tests/run_string_checks.rs`) compares with goldens of the binary before MIS-0060, `tests/expect/run/strings-check.*`.
- N8. No random-plan test of the binary's tracker (the scheduler's events are fuzzed since fix round 1). Still open.
- N9. Two gates of one run get different words for the same cause under `--fail-fast` (`failing: s0 cancelled` behind a skipped step, `cancelled` directly): settle DEC-0059's wording. Still open.
- N10. `--report-md /dev/null` prints `warning[CBK-0552] ... failed to fill whole buffer` (end of file on the last-byte read is turned into an error): treat it as "no last byte" and test it. **fixed (MIS-0060)**: `report_md_to_dev_null_prints_no_warning` (`crates/codebase/tests/run_checks.rs`).
- N11. The last-byte read makes `--report-md` open the file for reading too: a write-only file is now refused, and "nothing else of the file is read" in `docs/run.md` is no longer literally true. Read through a second read-only open and ignore its failure, or say so. **fixed (MIS-0060)**: a separate read-only open, `report_md_to_a_write_only_file_gets_the_table` (`crates/codebase/tests/run_checks.rs`).
- N12. A workflow of strings only is not reported as checks (the plan gives no steps for it): MIS-0053 must generate table steps. **fixed (MIS-0060)**: reported with `--report-md` and `--checks github`, `crates/codebase/tests/run_string_checks.rs` and `checks_github_posts_one_check_run_per_string_step` (`crates/codebase/tests/run_checks_github.rs`).
- N13. `work/prompts/reviewer-full.md` should say what to do when `gitleaks` is not on the PATH of the session (the check job of CI runs it). **obsolete**: DEC-0065 removed `reviewer-full.md`; the reviewer does not run the gate.
- N14. The report counts 1626 passed tests, reviewers count 1622 then 1624 on the same trees: the counts depend on the run. **obsolete**: DEC-0065, the counts are those of the one CI run.
