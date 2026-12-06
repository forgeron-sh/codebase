+++
id = "TSK-0098"
title = "run_junit flaked once in the `observe check` job"
status = "triage"
priority = ""
source = "NB-0098 (archive/notebook/NB-0098-run-junit-flaky-in-observe.md)"
closed_by = ""
+++

On b550524 (a commit that only adds a review document) the `observe check` job failed with one test, `codebase::run_junit a_failure_then_a_pass_across_attempts_is_flaky_and_a_stale_report_is_not_counted` (`crates/codebase/tests/run_junit.rs:249`: `all.len()` was 0, expected 4). The same code passed in the Linux `check` job of the same run, and in `check` and `observe check` on 5c019fe. The test is from MIS-0041. Probable cause: the report of attempt 2 is read before it is seen as newer than the start of the attempt (mtime granularity under load, `observe` runs the suite as a task with its own load). To reproduce: run the test in a loop under load (`cargo nextest run -p codebase --test run_junit --retries 0` with `-j` high). Not touched by MIS-0050. To be looked at with the next mission that touches `codebase/src/run`.
