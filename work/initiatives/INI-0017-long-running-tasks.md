+++
id = "INI-0017"
title = "Long-running tasks: `codebase run api#dev` starts the dev servers, waits for them to be ready and shuts them down cleanly"
justified_by = ["DEC-0080", "DEC-0063", "DEC-0057"]
status = "done"
+++

## Outcome

A task can be `persistent` (a dev server), say when it is ready (`ready_when`: a port, a log line, an HTTP answer) and be needed by other tasks, which wait for it. `codebase run api#dev` starts what the server needs, then the server, and stays until Ctrl-C, which stops everything. Several servers run at once with prefixed logs. A task that needs the terminal says `interactive`. None of them is ever cached, and the docs no longer say the cache is off by default.

## Why

The owner asked on 2026-12-05 whether `codebase run dev` could work like Turbo's dev tasks, and which commands must not be cached. Persistent tasks have been carried since MIS-0025 and refused by `run` (CBK-0528).

## Entry criteria

The cache is on by default (it is). DEC-0080 accepted.

## Exit criteria

1. `codebase run <project>#<persistent task>` runs it until Ctrl-C, and a dependant task starts only when `ready_when` holds (MIS-0122).
2. Ctrl-C leaves no process; a persistent task that dies fails the run; a task that never becomes ready times out (MIS-0121, MIS-0122).
3. An interactive task gets the terminal and nothing else runs beside it (MIS-0121, MIS-0123).
4. `docs/run.md`, `docs/plan.md` and `docs/cache.md` say the same thing as the code (MIS-0120 to MIS-0123).

## Missions

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0120 | `ready_when` as a table, `interactive`, plan checks, schemas, stale cache docs | none | T1 |
| MIS-0121 | the scheduler: readiness, service lifetime, failure, exclusive tasks | none | T1 |
| MIS-0122 | `run` starts persistent tasks: probes, wiring, output, Ctrl-C, docs | MIS-0120, MIS-0121 | T1 |
| MIS-0123 | `run` gives the terminal to an interactive task | MIS-0122 | T1 |

MIS-0120 and MIS-0121 run in parallel.

## Out of scope

`restart_on_change` and watch mode, probes by command or file, TLS in `http`, a daemon, remote execution of persistent tasks.

## Log

- 2026-12-05, thread "Lancer les dev servers avec codebase run": created with DEC-0080 and the four contracts.
- 2026-12-05, coder: MIS-0123 built (interactive tasks), status `review`.
- 2026-12-05, all four missions done (MIS-0120 to MIS-0123): `codebase run <project>#<persistent task>` runs a dev server until Ctrl-C, dependants wait for `ready_when`, an `interactive` task owns the terminal.
