+++
id = "TSK-0063"
title = "MIS-0040 review leftovers: weak tests, retry duplicates, small shape issues"
status = "triage"
priority = ""
source = "NB-0063 (archive/notebook/NB-0063-mis-0040-review-leftovers.md)"
closed_by = ""
+++

From the reviews of MIS-0040 (`work/runs/MIS-0040/review.md`, `review-2.md`).

- `the_rules_of_a_cut_run_are_those_of_its_results` passes on the code before dropping existed: it proves nothing alone.
- The fingerprint hash is NUL-separated: ambiguous when a field itself holds a NUL byte (findings with such text are not expected).
- A server that never answers holds the step 123 s per request (60 s timeout, 1 s, 60 s again): lower the total budget.
- `loopback_for_tests` is compiled into release builds of the library (the binary's route is debug-only).
- No test reaches the branch that writes SARIF compact without dropping results.
- A retried PATCH may post the same annotations twice.
- R2-N1: `ci_of` (`crates/codebase/src/main.rs:585`) prints `error[CBK-0541] ...` without the colon and with the fix and docs inline, unlike its siblings.
- R2-N2: `Debug` of `Client` prints the base URL; the binary never prints it, but a token in the host or path would show there.
- The contract's `git grep api.github.com` line cannot be literally true (older hits in `codebase-store`, `main.rs` help text, tool tests).
- A full `ci` on macOS and Windows has not run (off by owner decision 2026-12-03).
