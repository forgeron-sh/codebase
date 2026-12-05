+++
id = "MIS-0122"
title = "`codebase run api#dev` starts the dev server, waits for `ready_when` before its dependants, prints several servers with prefixes and stops them all on Ctrl-C"
initiative = "INI-0017"
status = "done"
depends_on = ["MIS-0120", "MIS-0121"]
decided = ["DEC-0080", "DEC-0063", "DEC-0066", "DEC-0039", "DEC-0065"]
touches = ["crates/codebase/src/run/", "crates/codebase/src/main.rs", "crates/codebase/tests/", "crates/codebase-run/", "schema/codebase-run-1.json", "tests/expect/", "docs/run.md", "docs/cache.md", "docs/plan.md", "docs/cli.md", "work/initiatives/INI-0017-long-running-tasks.md", "work/notebook/", "work/runs/MIS-0122/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase run` no longer refuses `persistent = true` (CBK-0528 is removed). It converts persistent tasks for the scheduler of MIS-0121 (a target of the run is `held`), starts them, and decides readiness with three probes: a line of the task's output contains `log`, a TCP connection to `port` succeeds on `127.0.0.1` or `::1`, an `http://` URL answers with a status below 400; all the probes given must hold. Dependants start when the service is ready. Several services run together, print with the prefix, and a Ctrl-C or a failure stops them all, with the grace and the kill, leaving no process. Such tasks are never cached, nor are tasks that need one.

## Why

DEC-0080. This is the part the user sees: `codebase run api#dev` or `codebase run web#e2e` (which needs `api#dev`).

## Constraints

- Probes live in a module of the binary's `run/` (no new dependency: `std::net` and a hand-written HTTP/1.0 `GET`, reading only the status line, with connect and read timeouts of a second each). `log` is a literal substring tested on each whole line the task prints, before the line is escaped for the terminal. The probes are polled by `Executor::ready` about every 100 ms, at most every 500 ms, and are never run by the scheduler; each probe attempt is bounded so that `ready` never blocks `wait` for more than a tick. `http` only follows no redirect.
- A service is started like any task (strict environment, PATH of `codebase exec`, its own process group, the prefix). When it is ready one line goes to standard error: `codebase: <id>: ready (<what held>) after <duration>`; when it is stopped because nothing needs it: `codebase: <id>: stopped (nothing needs it any more)`. A service not ready in time: `codebase: <id>: not ready after <timeout>` and state `timed out`.
- `held` is true for a service that a target of the run selects directly, and false for a service reached only through `needs`. The summary says `stopped` for a stopped service, the run JSON (`schema/codebase-run-1.json`, `state`) has `stopped`, and a service that is ready records `ready_ms` (the time from its start to ready) in the run JSON task entry, absent for other tasks; the schema and its golden are updated, and every existing golden of an ordinary run is unchanged byte for byte.
- Exit codes: the existing ones. A run stopped by Ctrl-C exits 130 even when it was only services. A persistent task that fails to start (`could not be started`, a program not on the PATH) is as for any task.
- Cache (`crates/codebase/src/run/cache.rs`, `docs/cache.md`): a persistent task is `uncacheable` with the existing reason, a task that needs a persistent task is `uncacheable` with a new reason (`needs a persistent task`), neither reads nor writes the store; the other tasks of the run are cached as before. `--observe` runs services for real as other tasks (its report is written when the run ends).
- `codebase run` with `--affected`, `--jobs`, `--continue`, `--fail-fast`, `--kill-grace`, `--json`, `--report-md`, `--annotate`, `--checks`, workflows and steps keeps working with services; a workflow step that targets a service is allowed (the step ends when the run stops it).
- Documentation: `docs/run.md` (the table of what is carried, the CBK-0528 line removed and the new codes described once with what, why and fix, a section "Long-running tasks" with the readiness rules, the lifetime rules and an example `codebase.toml`), `docs/cache.md` ("What is never cached"), `docs/plan.md` ("Limits": `persistent` and `ready_when` are acted on), `docs/cli.md` if it lists the exit codes or the options. New run error codes in the range CBK-0685 to CBK-0689 reserved here (not ready, a service that ended by itself, ...); a code that exists to be told once, in `docs/run.md`, and a test that every code is documented.
- Tests start real processes with only what a POSIX system has (`sh`, `sleep`, `printf`); a port is opened by the test itself (`std::net::TcpListener`) or by a small Rust test binary the coder adds under `crates/codebase/tests/` if one is needed; no Node, no Python. Tests must not leave a process (they check, by process group, after the run).
- The scheduler's guard `NotStarted("every slot is held by the services it needs")` (MIS-0121, NB-0129 N4) is made a plan error before the run: a task that needs a service and could never get a slot (`--jobs` smaller than the slots of the services it needs plus its own) is refused with a code of the range above. `docs/run.md` also says that a held service plus an independent exclusive task waits until Ctrl-C (NB-0129 N5). The run JSON schema: remove the `#[schemars(skip)]` of `StateName::Stopped` in `crates/codebase-run/src/document.rs`, regenerate `schema/codebase-run-1.json`, add `stopped` to the `state` list of `docs/run.md`, and decide (record in the report) whether `totals` gets its own `stopped` count (MIS-0121 counts it under `ok`).
- Library rules of `AGENTS.md`; no new dependency.

## Out of scope

`interactive` (MIS-0123), `restart_on_change`, watch mode, probes by command or file, TLS, Windows behaviour beyond what the existing process code gives (the Unix path is tested; the Windows build must still compile and clippy clean).

## Context

DEC-0080; `docs/run.md`, `docs/cache.md`; the scheduler of MIS-0121 and its fake executor; `crates/codebase/src/run/{process,prepare,cache,mod,output}.rs`; `crates/codebase/tests/{run_signals,run_cli,run_order,run_json,cache_run}.rs` (how Ctrl-C and process groups are tested today).

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| P1 | the probes | `cargo nextest run -p codebase --test run_probes` (or unit tests in the module, named in the report): `port` ready after a listener appears and not before, `http` ready on 200 and 302, not on 500 or a refused connection or a slow answer (bounded), `log` on a line split across two reads and not on a line only in an escaped form, several probes all required, a timeout |
| P2 | `run` starts a service and its dependants wait | `cargo nextest run -p codebase --test run_services`: `api#dev` (`sh -c 'printf "listening\n"; exec sleep 60'`, `ready_when = { log = "listening" }`) and `web#test` that needs it: `web#test` starts after the ready line and not before, the service is stopped when it ends and no process is left, exit 0, the summary shows `stopped`; the same with a `port` probe against a listener of the test; a service that never becomes ready times out, its dependant is skipped, exit 1 |
| P3 | held services, Ctrl-C and failure | the same test file: `codebase run api#dev web#dev` starts both with prefixed lines, none mixed; SIGINT to the run stops both within the grace and leaves no process, exit 130; a service that exits by itself fails the run and stops the other; `--continue` keeps the other running |
| P4 | cache, JSON, docs | `cargo nextest run -p codebase --test cache_run --test run_json --test run_cli`: services and their dependants are `uncacheable` with the right reason and never stored, a run with an ordinary task beside them still caches it; the run JSON golden has `stopped` and `ready_ms` and `schema/codebase-run-1.json` is in step; `docs/run.md` has no CBK-0528 and no "refused"; every new code is documented; `codebase check --strict` on this repository exits 0 |

## Stop when

- A service cannot be stopped without a process left (a child that left the process group): record the case, do not work around it with a pattern kill, stop.
- A probe needs a dependency outside `std`: record why, stop.
- The range CBK-0685 to CBK-0689 is taken on `main`: choose the next free range, record it (not a reason to stop).

## Log

- 2026-12-05 coder: P1 to P4 built on branch `mis-0122`. Status `review`. See `work/runs/MIS-0122/report.md` and `work/notebook/NB-0130-mis-0122-leftovers.md`.
- 2026-12-05, reviews: MIS-0122 and MIS-0123 valid (`work/runs/MIS-0122/review.md`, `work/runs/MIS-0123/review.md`); status `done`.
