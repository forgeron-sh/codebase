# MIS-0121 report

## What was built

The state machine of `codebase-run` now knows persistent tasks and exclusive tasks, tested only with a fake executor.

- Types (`types.rs`): `Task` gains `kind: Kind` (`Ordinary`, `Service { held, ready }`) and `exclusive`, and derives `Default` (existing call sites add `..Task::default()`). `Readiness` is `AtStart` or `Probe { timeout }`. `State::Stopped` (passed: `State::passed()` is `Ok`, `Flaky` or `Stopped`, used by `exit_code`, steps, `blocked_by` and the readiness of dependants). `Event::Ready { task, at }`. `Stop::Done`. `Executor::ready` answers `ReadyAnswer` (`Pending`, `Ready`, `Failed(String)`; the name `Readiness` was taken by the contract's `AtStart`/`Probe`), with a default of `Ready`.
- Scheduler (`schedule.rs`):
  - A service is started once, never retried, takes its `cpus` slots until it ends, and its deadline is the probe timeout until it is ready. `AtStart` is ready right after `Started`; a probe is asked each time the scheduler wakes, before the timeouts. A task that needs a service is ready when the service is ready and not being stopped.
  - A service that is not `held` is stopped (`Stop::Done`) when every dependant is done (ended or skipped), or, with no dependant, once it is ready. It ends `Stopped`. A service that ends by itself ends `Failed` (the executor's text, `ended by itself` for exit 0), not retried. `Failed(text)` from `ready` terminates it and ends it `Failed` with that text.
  - Under `Stop`, any failure also stops every running service (`Stop::FailFast`, state `Interrupted`); under `Continue` they run on; under `FailFast` they are stopped with the tasks.
  - Exclusive: starts only when nothing runs, nothing waits for a retry or for a class slot; while one runs, waits for a retry or for a class, nothing else starts; an exclusive task that is not startable holds back the ones after it in the order, as a task that does not fit its slots does.
- Binary (`crates/codebase/src/run/`): only the matches the new variants force, `Task::default()` for the defaults, `Stopped` mapped to the `ok` step state.
- `text.rs` prints `stopped` for the state; `document.rs` has `StateName::Stopped`; `docs/run.md` line of the summary states gained the word `stopped`.

## Milestones and checks

| Milestone | Check |
| --- | --- |
| S1 readiness | `tests/services.rs`: `a_service_ready_at_start_lets_its_dependant_start_at_once`, `a_dependant_waits_for_the_probe_and_ready_is_told_once_in_order`, `a_failed_readiness_ends_the_service_failed_and_skips_its_dependants`, `a_service_not_ready_in_time_is_stopped_and_times_out_after_the_grace_and_kill`, `the_readiness_timeout_only_counts_until_the_service_is_ready` |
| S2 lifetime | same file: `a_service_is_stopped_when_its_last_dependant_has_ended`, `a_skipped_dependant_counts_as_ended_for_the_service`, `a_service_nothing_needs_is_stopped_once_it_is_ready`, `a_held_service_runs_until_ctrl_c`, `a_service_that_exits_by_itself_has_failed_and_is_not_retried`, `a_service_takes_its_slots_for_as_long_as_it_runs`, `a_held_service_keeps_its_slot_from_a_task_that_waits_for_one`, `a_dependant_that_can_never_get_a_slot_fails_instead_of_waiting_for_ever` |
| S3 failure, `--continue`, steps | same file: `under_stop_...`, `under_continue_...`, `under_fail_fast_...`, `a_service_that_fails_stops_the_other_services_under_stop`, `a_step_with_a_service_task_succeeds_when_the_service_is_stopped`, `a_step_that_waits_for_a_step_with_a_service_task_starts_after_it_has_stopped` |
| S4 exclusive | `tests/exclusive.rs` (seven tests: waits for running tasks, nothing beside it, two never overlap, a retry lets nobody in, interrupted run skips it, waits for a service to stop, may run beside the service it needs); `cargo test -p codebase-run` passes whole; `cargo clippy --workspace --all-targets --locked -- -D warnings` is clean |

The environment has no `cargo-nextest`: `cargo test -p codebase-run` was used. `cargo test -p codebase --test run_json --test run_cli` still pass.

## Decisions where the contract left room

1. Deadlock guards, not in the contract. (a) An exclusive task may start while the services it directly needs run (they stop only after it ends): otherwise it never starts. (b) A task that waits behind an exclusive one that cannot start yet may still pass it when it needs a running service (it is what lets the service stop). (c) When only services run, no retry or class wait is pending, and a ready task that needs one of them cannot start (the services hold the slots, for instance `--jobs 1`), it fails with `NotStarted("every slot is held by the services it needs")` instead of waiting for ever. MIS-0122 should make this a plan error before the run.
2. `ReadyAnswer::Failed` terminates the service with `Stop::FailFast` (event `Terminate`), and it ends `Failed` with the text when the process is gone.
3. A service that exits with status 0 by itself ends `Failed("ended by itself")`.
4. `Task::default()` has `cpus: 0`, which the scheduler already takes as 1.
5. Stop-when about the JSON schema: `schema/codebase-run-1.json` is pinned by a golden test. `StateName::Stopped` is marked `#[schemars(skip)]` so the schema is unchanged; the JSON can print `stopped` but the schema does not list it. MIS-0122 removes the `skip` and regenerates the schema. The totals count a stopped task under `ok` (the summary line and the JSON `totals` keep their shape); MIS-0122 may add a `stopped` count.
6. `docs/run.md` got `stopped` in the summary's list of states only; the JSON `state` list is left for MIS-0122 with the schema.
7. The binary prints nothing for `Event::Ready`, and `Stop::Done` has a terminate line (`nothing needs it any more`) that no run produces yet.

## What was not done

No process, probe, conversion from the plan, output or terminal work (out of scope). Existing tests were changed only to add `..Task::default()`, an `Event::Ready` and `Stop::Done`/`State::Stopped` arm to exhaustive matches; no assertion was changed.
