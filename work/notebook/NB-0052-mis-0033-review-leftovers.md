+++
id = "NB-0052"
title = "MIS-0033 review leftovers: strict-environment regression test, builtins in the plan JSON, quadratic step lines"
status = "open"
+++

From the review of MIS-0033 (`work/runs/MIS-0033/review.md`).

- No regression test checks that a normal task of a workflow that also holds `codebase:check` keeps the strict environment (`crates/codebase/tests/run_workflow.rs`); the reviewer checked it by hand with canaries at `--jobs 1` and `--jobs 4`.
- `codebase:check` is in the plan JSON's `builtins`, not in `tasks`: a consumer that runs only `tasks` silently skips it. `docs/plan.md` should say so for consumers.
- Finding the line of each failing step is quadratic (`crates/codebase-plan/src/sources.rs`), a duplicated step points at its first occurrence, and the errors are not capped (10 000 failing steps print 50 001 lines).
- The report's list of tests fixed after their commit leaves out the round-2 rewrite of `run_workflow.rs` (d922197); its Round 2 section describes it.
