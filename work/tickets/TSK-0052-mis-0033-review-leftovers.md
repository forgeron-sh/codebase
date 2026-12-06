+++
id = "TSK-0052"
title = "MIS-0033 review leftovers: strict-environment regression test, builtins in the plan JSON, quadratic step lines"
status = "triage"
priority = ""
source = "NB-0052 (archive/notebook/NB-0052-mis-0033-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0033 (`work/runs/MIS-0033/review.md`).

- No regression test checks that a normal task of a workflow that also holds `codebase:check` keeps the strict environment (`crates/codebase/tests/run_workflow.rs`); the reviewer checked it by hand with canaries at `--jobs 1` and `--jobs 4`. **fixed (MIS-0035)**: `the_other_tasks_of_a_workflow_keep_the_strict_environment` (`crates/codebase/tests/run_workflow.rs`).
- `codebase:check` is in the plan JSON's `builtins`, not in `tasks`: a consumer that runs only `tasks` silently skips it. `docs/plan.md` should say so for consumers. **fixed (MIS-0035)**: `docs/plan.md`, section Output, says a consumer that reads `tasks` alone skips it (checked by hand).
- Finding the line of each failing step is quadratic (`crates/codebase-plan/src/sources.rs`), a duplicated step points at its first occurrence, and the errors are not capped (10 000 failing steps print 50 001 lines). The duplicated step: **fixed (MIS-0035)**, `a_duplicated_step_of_the_merged_contract_points_at_its_own_line` (`crates/codebase-plan/tests/workflow.rs`). The quadratic search and the errors not capped: still open.
- The report's list of tests fixed after their commit leaves out the round-2 rewrite of `run_workflow.rs` (d922197); its Round 2 section describes it. **obsolete**: a remark on a report of a closed mission.
