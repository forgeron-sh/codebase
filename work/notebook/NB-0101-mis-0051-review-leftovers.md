+++
id = "NB-0101"
title = "MIS-0051 review leftovers: a `when` that aborts, the `when` of a plan unbounded, small step rules"
status = "open"
+++

# NB-0101 MIS-0051 review leftovers

Non-blocking findings of the MIS-0051 review (round 1). N1 deserves its own hardening mission.

- N1. A `when` can abort the process: 80 nested parentheses or 100 nested `[` give a stack overflow (exit 134), and 34 chained `['a'].map(s, s + s)` give a 2 GB allocation failure (the 2 s deadline cannot interrupt one copy). Inherited from the engine of DEC-0049 (same abort for a level-2 rule on the old binary), but `when` is evaluated on every `plan` and `run`, with layers from remote sources. Bound the text length and the nesting depth of an expression before parsing (a few KB, depth 32), for rules and `when` alike; say in DEC-0049's revisit that the deadline does not bound allocation. **fixed (MIS-0060)**: `bounded` (`crates/codebase-rules/src/expr.rs`) refuses a text over 8192 bytes or 32 levels before it is parsed; `crates/codebase-rules/tests/bounds.rs` and `crates/codebase/tests/cel_bounds.rs`. The sentence for DEC-0049's revisit is in NB-0112.
- N2. The `when` budget and deadline are per instance and an error does not stop the loop: 256 instances x 2 s is 8.5 minutes. Stop at the first failing `when` of a step, or give a total deadline per plan. **fixed (MIS-0060)**: one error per step and a total deadline of 10 s, `crates/codebase-plan/tests/when_total.rs`.
- N3. A step skipped by `when` or `platform` that needs a failed step still counts as passed (DEC-0057 6 read literally); the dependant task is blocked "by the skipped step" and the text does not name the failure behind it. Say so in `docs/run.md` or name the failed task. Still open (out of the scope of MIS-0060).
- N4. `env.NAME` on a declared name that is not set is CBK-0362: the message could add "declared but not set: use has(env.NAME)". The `\u{a}` escapes in a `matches` regex error are printed literally. The hint: **fixed (MIS-0060)**, `an_unset_declared_name_of_env_says_how_to_test_it` (`crates/codebase/tests/step_rules.rs`). The `\u{a}` escapes of a `matches` error: still open.
- N5. The `platform` axis accepts the aliases `linux-x64` and `linux-arm64` of `--platform`, which never equal the machine's id (`linux-x64-gnu`): that instance is always skipped. Accept only the eight ids, or match the alias. **fixed (MIS-0060)**: `same_platform` (`crates/codebase-plan/src/graph/instances.rs`), `a_platform_alias_matches_the_run_of_its_system_and_architecture` (`crates/codebase/tests/step_rules.rs`).
- N6. The J3 property test (500 environments) checks the evaluator's own map; a test that sets undeclared variables in the process environment and runs `codebase plan` would pin `declared_values`. Still open.
- N7. The 4 axes x 64 values timing was measured in debug only (0.02 s). Still open.
- N8. `"!unit"` in a later layer does not remove a table step (known since MIS-0050, NB-0099): remove either form or document it; more visible once layers ship matrix steps (MIS-0053). Still open (out of the scope of MIS-0060).
- N9. The builtin `codebase:check` in a step with a `matrix` is planned once for all instances: refuse a matrix over a builtin or document it. **fixed (MIS-0060)**: refused, CBK-0554, `a_matrix_over_codebase_check_is_cbk_0554` (`crates/codebase/tests/step_rules.rs`).
- Process: the CLI tests of MIS-0051 were committed with the code, not before it. **obsolete**: a remark on the process of a closed mission.
