# MIS-0122 review (reviewer)

**Verdict: valid.** No blocking finding. One caveat: the Linux `check` job was still running when this was written (see CI).

## CI cited

Run 47575146134 (`ci`), sha `3aa2c96c40ba36ee3a9f6edd7a6013a71f806927`. At review time `scope`, `action`, `action-remote`, `checks-report` and the fan-out jobs were `success`; `check (ubuntu-24.04)` (job 145846728619) was `in_progress`, so its test counts are not recorded here. If it ends red, its failure is the first finding.

## New tests, run by name (`CARGO_TARGET_DIR=/home/claude/target-review`)

- `cargo test -p codebase --test run_services`: 9 passed (the 8 tests of the report plus the fixture tool).
- `cargo test -p codebase --bin codebase probe`: 11 passed.
- `cargo test -p codebase --test run_json --test cache_run`: 51 and 9 passed.

## Milestones

| Line | Covering check (read) | Holds |
| --- | --- | --- |
| P1 probes | `probe.rs` unit tests: `a_port_is_ready_after_a_listener_appears_and_not_before`, `http_is_ready_on_200_and_on_302_and_follows_no_redirect`, `http_is_not_ready_on_500_or_a_refused_connection_or_nonsense`, `a_slow_http_answer_is_bounded`, `a_log_text_is_seen_on_a_whole_line_split_across_two_reads`, `a_log_text_is_matched_on_the_raw_line_not_on_the_escaped_one`, `the_probes_are_all_required`, `a_service_with_no_answer_is_never_ready_and_each_probe_is_polled_often`. The timeout is checked in `run_services` | yes |
| P2 | `a_dependant_starts_after_the_ready_line_and_the_service_stops_at_the_end` (order file, ready and stopped lines, `stopped` in the summary, no process left), `a_port_probe_waits_for_a_listener_the_test_opens`, `a_service_that_never_becomes_ready_times_out_and_its_dependant_is_skipped` | yes |
| P3 | `two_held_services_print_with_prefixes_and_ctrl_c_stops_both`, `a_service_that_exits_by_itself_fails_the_run_and_stops_the_other`, `with_continue_the_other_service_keeps_running_after_one_ended`, plus the missing-program and CBK-0687 tests | yes |
| P4 | `cache_run::a_service_and_a_task_that_needs_one_are_never_stored_but_the_others_are`, `run_json` golden `tests/expect/run/services.json`, `codebase-run` `document` and `codes` tests (schema in step, codes documented once, no CBK-0528) | yes. `codebase check --strict` is cited from the report, not re-run here. |

## What I tried to break

The riskiest invariant is `held` (`services.rs`) together with "no process left". I used a scratch repository outside the repo, with two projects and a `dev` service. Its script starts a background grandchild (`(sleep 301 &)`) and then does `exec sleep 302`.

- `codebase run '*#dev'`: both services were still alive after 6 s, so a selector target is held. SIGINT to the run stopped both. The summary showed 2 interrupted, and `pgrep` found no `sleep` left, the grandchild in the process group included.
- A workflow whose step is `test` (which needs `dev`): `dev` is not held. Each `dev` was stopped when its `test` ended ("nothing needs it any more"), exit 0, no process left.
- A workflow whose step is `dev`: the run stayed alive until SIGINT and left no process.

Nothing broke. I did not try a child that leaves the process group with `setsid`. That is the case the mission's Stop clause says to record and not work around.

## Rules

- No `unwrap`, `expect`, `panic` or indexing in the library code of `probe.rs` (the `expect`s are after line 237, in `mod tests`), `services.rs`, or the added lines of `process.rs`.
- No `Cargo.toml` or lockfile change, and no new dependency.
- Every touched file is inside `touches`. `examples/` is untouched.
- The test commits come before the code (55f2e6e before 4808e6b, 0e12951 before 3b4f2d2).
- The edits made after a test's commit are named in the report (`codes.rs`, `plan_cli`, `run_env`).

## Findings

None blocking.

## Notebook candidates

1. `services::held` treats any non-empty `workflow_steps` as "a target selects it". A service reached only through `needs` is not held in the workflow case I tried, so it works. The check depends on the plan filling `workflow_steps` only for tasks a step selects directly. A test with a workflow of `test` and a service `dev`, asserting `dev` is not held, would pin that. `run_services` has none.
2. `ready` reads an atomic flag set by a polling thread, and a probe that has held stays held (latching). A service that stops listening after it became ready is not noticed by the probes. This is documented in the report and fine for DEC-0080, but worth one line in `docs/run.md`.
3. CBK-0688 and CBK-0689 are reserved and unused. This is fine, and noted so nobody takes them for a gap.
4. `crates/codebase/src/run/mod.rs`: the comment "The builtin steps first, as the tasks of the document." sits above `take_ready_ms` and is misplaced.
