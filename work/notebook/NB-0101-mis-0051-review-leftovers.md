# NB-0101 MIS-0051 review leftovers

Non-blocking findings of the MIS-0051 review (round 1). N1 deserves its own hardening mission.

- N1. A `when` can abort the process: 80 nested parentheses or 100 nested `[` give a stack overflow (exit 134), and 34 chained `['a'].map(s, s + s)` give a 2 GB allocation failure (the 2 s deadline cannot interrupt one copy). Inherited from the engine of DEC-0049 (same abort for a level-2 rule on the old binary), but `when` is evaluated on every `plan` and `run`, with layers from remote sources. Bound the text length and the nesting depth of an expression before parsing (a few KB, depth 32), for rules and `when` alike; say in DEC-0049's revisit that the deadline does not bound allocation.
- N2. The `when` budget and deadline are per instance and an error does not stop the loop: 256 instances x 2 s is 8.5 minutes. Stop at the first failing `when` of a step, or give a total deadline per plan.
- N3. A step skipped by `when` or `platform` that needs a failed step still counts as passed (DEC-0057 6 read literally); the dependant task is blocked "by the skipped step" and the text does not name the failure behind it. Say so in `docs/run.md` or name the failed task.
- N4. `env.NAME` on a declared name that is not set is CBK-0362: the message could add "declared but not set: use has(env.NAME)". The `\u{a}` escapes in a `matches` regex error are printed literally.
- N5. The `platform` axis accepts the aliases `linux-x64` and `linux-arm64` of `--platform`, which never equal the machine's id (`linux-x64-gnu`): that instance is always skipped. Accept only the eight ids, or match the alias.
- N6. The J3 property test (500 environments) checks the evaluator's own map; a test that sets undeclared variables in the process environment and runs `codebase plan` would pin `declared_values`.
- N7. The 4 axes x 64 values timing was measured in debug only (0.02 s).
- N8. `"!unit"` in a later layer does not remove a table step (known since MIS-0050, NB-0099): remove either form or document it; more visible once layers ship matrix steps (MIS-0053).
- N9. The builtin `codebase:check` in a step with a `matrix` is planned once for all instances: refuse a matrix over a builtin or document it.
- Process: the CLI tests of MIS-0051 were committed with the code, not before it.
