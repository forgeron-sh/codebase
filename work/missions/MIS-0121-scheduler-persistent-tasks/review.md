# MIS-0121 review (reviewer)

**Verdict: blocking.** One blocking finding (S2/S3 line false in an edge case: a hang).

CI: the Linux `check (ubuntu-24.04)` job on sha 2addfb8 was `in_progress` when written; the other jobs are green. Cite the final result before merging.

## Tests run

`cargo test -p codebase-run --test services --test exclusive`: 19 and 7 passed.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| S1 | `services.rs` readiness tests (AtStart, Probe plus single ordered `Ready`, `Failed(text)`, timeout then grace and kill) | yes |
| S2 | `services.rs` lifetime tests (Done stop, held until Ctrl-C, exit by itself, slots) | **no, see B1** |
| S3 | `services.rs` Stop / Continue / FailFast and steps tests | **no, see B1** (the Continue case) |
| S4 | `exclusive.rs` (7 tests), run crate tests | yes for the cases tested |

Library rules, no new dependency, schema `codebase-run-1.json` untouched (`StateName::Stopped` is `schemars(skip)`), and every touched file is inside `touches`.

## What I tried to break

Scratch worktree outside the repo (removed afterwards), fake executor, services with exclusive tasks and `--jobs 1`:

- Under `OnFailure::Stop`, every shape I tried terminates (a service with a dependant or an exclusive dependant at `jobs = 1` ends through the `fail_stuck` guard; the dependant fails, services are interrupted, exit 1). Two exclusive tasks that need one service at `jobs = 8`: fine, exit 0.
- **B1, hang.** Service `api` (not held, AtStart), task `t` needing `api`, `jobs = 1`, `OnFailure::Continue`: the run never returns. The same with an exclusive dependant instead of `t`, and with two exclusive dependants plus `t`. With `jobs = 2` it terminates with exit 0.

## Blocking finding

**B1. `crates/codebase-run/src/schedule.rs:327-346` (`run`), `fail_stuck` at 1063.** `stop_idle_services` runs before `fail_stuck` in each iteration. Under `--continue`, `fail_stuck` fails the dependant (Place becomes Done) but nothing then stops the service (under `Stop` the failure itself stops services, which hides the bug). The loop reaches `executor.wait` with only a running service that nobody asked to stop, so it waits until the service exits or Ctrl-C. The real executor would block the same way: a process-less hang with a live service. This makes S2 ("a service is asked to stop when its last dependant has been ended or skipped, and the run exits 0" and the stuck-slot guard the report added) and S3 ("under Continue services keep running and independent tasks still run", finished run) false for `jobs` smaller than the services plus the dependant. Fix: call `stop_idle_services` again after `fail_stuck` (or loop until neither acts), and add a test for `Continue` at `jobs = 1`.

## Notebook candidates

- The guard `NotStarted("every slot is held by the services it needs")` is the coder's addition; MIS-0122 must make it a plan error before the run, as the report says.
- A held service plus an independent exclusive task waits until Ctrl-C by design (exclusive needs nothing running); worth a sentence in `docs/run.md` when MIS-0122 documents services.
- `ReadyAnswer` vs contract `Readiness` naming is slightly confusing across crates.
