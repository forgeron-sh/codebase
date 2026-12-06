+++
id = "TSK-0099"
title = "MIS-0050 review leftovers: `check --contract` with `extends`, the B3 test, cyclic inputs"
status = "triage"
priority = ""
source = "NB-0099 (archive/notebook/NB-0099-mis-0050-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the three MIS-0050 reviews.

1. `check --contract` on a text with `extends` also skips "`codebase:x` is no built-in", which depends on the text alone. Keep that sub-rule per text, or say so in `docs/cli.md`. **fixed (MIS-0060)**: `unknown_builtins` (`crates/codebase-contract/src/workflow.rs`) keeps the rule per text, `check_contract_on_a_text_with_extends_reports_a_step_that_is_no_built_in` (`crates/codebase/tests/step_rules.rs`).
2. The B3 test (`a_text_with_extends_keeps_its_own_step_rules`) asserts only `codebase lock`. Asserting the same code from `check` and `plan` would pin the shared loader per command. Still open.
3. The J3 property test cannot cover cyclic inputs (the plan refuses them); the run still ends for those through the crate API. **obsolete**: a cycle is refused before anything runs, so there is no run to end.
4. API-level tests of J1 to J3 were committed with the code they test, not before. **obsolete**: a remark on the process of a closed mission.
