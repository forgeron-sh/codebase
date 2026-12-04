# NB-0099 MIS-0050 review leftovers

Non-blocking findings of the three MIS-0050 reviews.

1. `check --contract` on a text with `extends` also skips "`codebase:x` is no built-in", which depends on the text alone. Keep that sub-rule per text, or say so in `docs/cli.md`.
2. The B3 test (`a_text_with_extends_keeps_its_own_step_rules`) asserts only `codebase lock`. Asserting the same code from `check` and `plan` would pin the shared loader per command.
3. The J3 property test cannot cover cyclic inputs (the plan refuses them); the run still ends for those through the crate API.
4. API-level tests of J1 to J3 were committed with the code they test, not before.
