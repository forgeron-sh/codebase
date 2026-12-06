# MIS-0051 report (coder, condensed by the orchestrator)

Full lane, T2. Base 4b91fac. Commits 9be05a3 (contract, rules host `when`), 40bcfcf (plan: matrix instances, `when` at plan time), 68bc384 (run, docs), d9654c6 (mission status and Log).

- Contract: `matrix` (axes `project`, `platform`, literal lists; at most 4 axes and 256 instances) and `when` (CEL, plan time, reads declared environment names only); codes CBK-0573 to CBK-0579. CBK-0573 to CBK-0578 are per text; CBK-0579 (names of `env`) is whole-contract, found on the merged contract.
- Plan: instances `<id> (<v1>, <v2>)`, task instances `<project>#<task>[<axis>=<value>]`; plan-time skips carried by `Step::skip` (`when`, `platform`); 257 projects on a `project` axis give CBK-0705.
- Run: `CODEBASE_MATRIX_*` given only to the instance's processes, never from the parent or `NAME=value` words; run JSON `reason` gains `when` and `platform`; schemas regenerated.
- Tests: contract, rules `when`, plan `matrix`, CLI `plan_matrix`, `run_matrix`, extended `exec`; 5 plan goldens.
- Guard: 20 of 33 black-box tests fail on 4b91fac; the two byte-identity checks pass on both.
- Gate (coder): fmt, clippy workspace, nextest 1571 passed 10 skipped, `xtask shop --check`, `codebase check`, `cargo deny`, `lint-selftest`; 64 mission tests run 5 times.
- Not done: the 4 axes of 64 values timing was measured in debug only (0.04 s). API tests were written in the same commit as the code.
- Tests changed after their commit: `matrix_and_when_are_unknown_keys_until_mis_0051` replaced (the key is now valid); the `allowed()` oracle of `exec.rs` excludes `CODEBASE_MATRIX_*`.
