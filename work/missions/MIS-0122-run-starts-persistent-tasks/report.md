# MIS-0122 report (coder)

## What was built

`codebase run` runs services (`persistent = true`) with the scheduler of MIS-0121.

- `crates/codebase/src/run/probe.rs`: the three probes on `std` only. `port` connects to `127.0.0.1` then `[::1]` (1 s connect timeout each); `http` is a hand-written HTTP/1.0 `GET` (connect and read timeouts of 1 s, only the status line is read, no redirect, ready below 400); `log` is a `LogWatch` that the output readers call on each whole raw line, before escaping. A `Prober` thread asks the probes every 100 ms and the executor's `ready` only reads an atomic flag, so a probe attempt can never make `wait` block longer than a tick. A probe that held stays held. The thread stops when the `Handle` is dropped.
- `process.rs`: `start` creates the `LogWatch` and the `Prober` of a service; `ready` answers from it; the events print `codebase: <id>: ready (<what held>) after <duration>`, `codebase: <id>: stopped (nothing needs it any more)` and `codebase: <id>: not ready after <timeout>`; the time to ready is kept for the run JSON. CBK-0685 (not ready) and CBK-0686 (a service ended by itself) are printed as diagnostics after the lines.
- `prepare.rs`: the CBK-0528 refusal is gone; `Prepared.service` holds the probes and the timeout. `mod.rs` converts a persistent task into `Kind::Service` (`Readiness::AtStart` with no probe, else `Probe { timeout }`), computes `held` (`services.rs`) and refuses before the run a task that could never get a slot (CBK-0687, exit 1).
- `cache.rs`: a task that needs a persistent task is `uncacheable` with the reason "the task needs a persistent task"; the service keeps the existing reason.
- `codebase-run`: codes CBK-0685 to CBK-0687 (`SERVICES_ALL`), CBK-0528 removed; `StateName::Stopped` is in the schema, the task entry has `ready_ms`, `schema/codebase-run-1.json` regenerated.
- Docs: `docs/run.md` (table, the three codes, a section "Long-running tasks" with readiness, lifetime, cache, slots and an example; the JSON `state` list and `ready_ms`; the exclusive-task wait of NB-0129 N5), `docs/cache.md`, `docs/plan.md` (Limits). `docs/cli.md` lists no run exit code or option, so it is unchanged.

## Milestones and checks

| Id | Check | Result |
| --- | --- | --- |
| P1 | unit tests in `crates/codebase/src/run/probe.rs` (`cargo test -p codebase --bin codebase probe`): port closed then open (and IPv6 only), http 200 and 302 ready, 500, 404, nonsense, refused, https not ready, a silent server bounded below 2 s, log on a whole line, a half line is no line, the raw line and not the escaped form, several probes all required, polling within a second, the `ready (...)` text | pass |
| P2 | `cargo test -p codebase --test run_services`: `a_dependant_starts_after_the_ready_line_and_the_service_stops_at_the_end` (order file, ready and stopped lines, summary `stopped`, no process), `a_port_probe_waits_for_a_listener_the_test_opens`, `a_service_that_never_becomes_ready_times_out_and_its_dependant_is_skipped` (CBK-0685, exit 1) | pass |
| P3 | same file: `two_held_services_print_with_prefixes_and_ctrl_c_stops_both` (exit 130, no process), `a_service_that_exits_by_itself_fails_the_run_and_stops_the_other` (CBK-0686), `with_continue_the_other_service_keeps_running_after_one_ended`, `a_service_whose_program_is_missing_is_refused_as_any_task` (exit 4), `a_task_that_could_never_get_a_slot_is_a_plan_error_before_anything_starts` (CBK-0687) | pass |
| P4 | `cache_run` (`a_service_and_a_task_that_needs_one_are_never_stored_but_the_others_are`), `run_json` (golden `tests/expect/run/services.json`; every other golden unchanged), `run_cli`, `plan_cli`, `run_env`, `codebase-run` `document` and `codes` tests (schema in step, `stopped`, `ready_ms`, codes documented once, no CBK-0528, no persistent-refused line); `codebase check --strict` exits 0 | pass |

`cargo nextest` is not installed: `cargo test` was used. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. Also run: `run_signals`, `run_order`, `run_workflow`, `run_output`, `run_steps`, `run_matrix`, `run_junit`, `observe_cli`, all pass.

## Decisions where the contract left room

- **`totals` has no `stopped` count.** A stopped service stays under `ok` (as MIS-0121 counts it), so the summary line and every existing golden keep their shape; the per-task `state` says `stopped`.
- **`held`.** The plan does not say which tasks a target selected, and `codebase-plan` is outside `touches`. `services.rs` decides it from the targets as the plan reads them: a bare name, `project#name` (id or alias) or `selector#name` (`codebase_rules::Selector`), or a non-empty `workflow_steps`. See NB-0130 N1.
- **The slot check (CBK-0687)** counts the services a task needs directly plus its own slots, each capped at `--jobs`. The scheduler's guard stays for the cases it does not see.
- **Probes latch**: a probe that held is not asked again, so "all must hold" means each has held once.
- **Test fixed after its commit:** `crates/codebase-run/tests/codes.rs` expected consecutive codes from CBK-0527 (CBK-0528 is now gone), so the test allows the one gap and asserts CBK-0528 is absent; `plan_cli` docs test asked `docs/run.md` for "CBK-0528" and now asks for "Long-running tasks"; the `persistent` case of `run_env` (it asserted the refusal) is removed.
- The codes CBK-0688 and CBK-0689 are unused and kept for the range.

## Not done

- `interactive` (MIS-0123), `restart_on_change`, watch mode, other probes, TLS.
- Windows: nothing new; the tests of services are Unix only. The Windows build compiles and clippy is clean on Linux only (no Windows run here).
- A held service plus an independent exclusive task waits until Ctrl-C: documented, not changed.
