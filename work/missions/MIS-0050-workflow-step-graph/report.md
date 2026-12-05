# MIS-0050 report (coder, condensed by the orchestrator)

Full lane, T2. Commits 0d61319, 9d15be0, ae08ac3, 3543362 (code and tests), 9b79c03 and b6e7de0 (mission status and Log).

- Contract: a workflow step is a string or a table `{id, targets, needs}`; `targets = []` is a gate; layers merge steps by id; step cycles are contract errors (CBK-0566..0572).
- Plan: `Plan.steps` optional beside `tasks`; absent for a string-only workflow; cycles through tasks and steps are plan errors (CBK-0521).
- Run: steps are barriers in the scheduler (`run_steps`; `run` is `run_steps` with none); states success, failure, timed_out, cancelled, skipped (blocked_by_step, after_failure, not_affected); run JSON `steps[]`; text `needs step X, which failed`.
- Tests: contract and plan goldens (`tests/expect/plan/steps-*`), `codebase-run/tests/steps.rs` (1000 seeded random plans with an oracle, run 8 times), CLI `run_steps.rs` and `run_steps_modes.rs` (jobs, observe, affected).
- Guard check on the code before the change: 11 of 16 black-box tests fail there with `CBK-0107 invalid type: map, expected a string`; byte-identity checks were shown failing by a temporary mutation.
- Gate (coder): fmt, clippy, nextest 1499 passed 10 skipped, `xtask shop --check`, `codebase check` clean. Not run by the coder: `cargo deny`, `lint-selftest`, macOS and Windows (CI).
- API level tests of J1 to J3 are committed with the code they test, not before (they would not compile).
- No file outside `touches`.
