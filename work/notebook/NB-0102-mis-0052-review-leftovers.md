# NB-0102 MIS-0052 review leftovers

Non-blocking findings of the MIS-0052 reviews (rounds 1 and 2).

- N1. Frame lines of the live block are cut by characters, not columns: a wide character in a workflow name or a task id makes a frame wrap and the redraw leaves stale lines. Count display width; make the width test assert it.
- N2. `--checks github` is not interruptible and has no total deadline (a hung server holds the run about 2 minutes, 49 minutes with 50 slow answers). Poll the interrupt flag between attempts and bound the whole posting.
- N3. `--report-md` does not escape `&`, a leading `#`, `~` or `@`, and bare URLs auto-link (contract text only, never task output).
- N4. A live block taller than the terminal leaves stale copies in the scrollback (30 steps on 24 rows; a 51-instance matrix is the expected case). Cap the block to the terminal height or fall back to the transition lines.
- N5. The tracker is quadratic: 1000 chained steps 1.3 s, 4000 steps 15.8 s.
- N6. `CODEBASE_TEST_REPORT_MD_LIMIT` below the heading size writes an empty file with no "more checks not shown" row.
- N7. `a_run_of_tasks_and_a_workflow_of_strings_print_what_they_printed` compares the new binary with itself: pin it with a stored golden of the old output.
- N8. No random-plan test of the binary's tracker (the scheduler's events are fuzzed since fix round 1).
- N9. Two gates of one run get different words for the same cause under `--fail-fast` (`failing: s0 cancelled` behind a skipped step, `cancelled` directly): settle DEC-0059's wording.
- N10. `--report-md /dev/null` prints `warning[CBK-0552] ... failed to fill whole buffer` (end of file on the last-byte read is turned into an error): treat it as "no last byte" and test it.
- N11. The last-byte read makes `--report-md` open the file for reading too: a write-only file is now refused, and "nothing else of the file is read" in `docs/run.md` is no longer literally true. Read through a second read-only open and ignore its failure, or say so.
- N12. A workflow of strings only is not reported as checks (the plan gives no steps for it): MIS-0053 must generate table steps.
- N13. `work/prompts/reviewer-full.md` should say what to do when `gitleaks` is not on the PATH of the session (the check job of CI runs it).
- N14. The report counts 1626 passed tests, reviewers count 1622 then 1624 on the same trees: the counts depend on the run.
