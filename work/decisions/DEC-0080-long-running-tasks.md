+++
id = "DEC-0080"
title = "A long-running task is `persistent`, says when it is ready with a `ready_when` table, and `codebase run` waits for it; a task that takes the terminal is `interactive`; neither is ever cached"
kind = "product"
status = "accepted"
supersedes = []
affects = ["design/06", "design/02", "DEC-0063", "INI-0017"]
+++

## Context

`persistent = true` and `ready_when` have been carried since MIS-0025 and refused by `codebase run` (CBK-0528): there is no way to say "start the API, wait until it answers, then start the web app and the tests". The owner asked (2026-12-05) for `codebase run api#dev` to start the dev servers of a repository, for the cache to leave them alone, and for a task that needs the terminal. `design/06` section 13 and `design/02` sketch the field; `ready_when` is a free string in the contract today.

## Choice

1. **`persistent = true`**: the task is a service. It does not end by itself. It is never cached (DEC-0063, `docs/cache.md`), has no `retries` and no `timeout` (the time to be ready is `ready_when.timeout`), and is started once. A persistent task that ends while the run goes on has failed, whatever its exit code.
2. **`ready_when` is a table**, valid only on a persistent task: `port` (a TCP port that accepts a connection on `127.0.0.1` or `::1`), `log` (a text that appears in a line of its standard output or error, a literal substring, no pattern), `http` (an `http://` URL that answers with a status below 400; no TLS), and `timeout` (a duration, default `60s`, at most `1h`). At least one of `port`, `log`, `http`; when several are given, all must hold. A task that is not ready at its timeout is stopped and has timed out; the tasks that need it are skipped. A persistent task with no `ready_when` is ready as soon as its process starts, and no task may need it (a plan error): the race it would create is not hidden.
3. **Dependants wait for ready.** A task that needs a persistent task starts when that task is ready, not when it ends. Such a task is never cached (its result depends on a running service that its key does not see).
4. **Lifetime.** A persistent task that is a target of the run (named by the user, or selected by a target such as `*#dev`) keeps the run alive: the run lasts until Ctrl-C, or until a task fails (a failure stops every persistent task, as `--fail-fast` does, unless `--continue`). A persistent task that is only reached as a dependency is stopped, with the usual termination and grace, when every task that needs it has ended; its state is `stopped` and it counts as passed. Ctrl-C ends the run as today (exit 130): every persistent task gets the termination request, then the kill after the grace, and no process is left.
5. **Several persistent tasks** run in parallel and print with the prefix `<project>#<task> | ` already used; the lines of two tasks never mix inside a line. A persistent task takes a `--jobs` slot while it runs.
6. **`interactive = true`** (new, a boolean, default false): the task owns the terminal. Its standard input, output and error are the terminal's, nothing is prefixed or captured, it is never cached, and it is exclusive: it starts only when no other task runs and nothing starts while it runs. At most one interactive task is selected per run (a plan error otherwise), and it may not need a persistent task (the service would write to the same terminal). It may itself be persistent (a dev server with keyboard shortcuts). Its process stays in the terminal's foreground group, so Ctrl-C reaches it directly; Codebase never signals its own group.
7. `restart_on_change` and watch mode (`design/06` section 13) are not part of this decision.

## Consequences

`ready_when` changes from a string to a table: the string form never did anything, and the contract is not yet stable, so there is no migration (the fixtures that used a string are updated). `schema/codebase-1.json` and `schema/codebase-plan-1.json` change; the run JSON gets the state `stopped`. The work is cut in four missions (INI-0017). Revisit if a second probe kind (a command, a file) is asked for.

Accepted 2026-12-05 by the owner's delegation in the project chat ("tu as mon feu vert pour ce genre de décisions"). The owner may reopen it.
