+++
id = "MIS-0026"
title = "`codebase run`: the scheduler and the processes, with a strict environment, without a cache"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0025"]
decided = ["DEC-0006", "DEC-0008", "DEC-0020", "DEC-0021", "DEC-0039"]
touches = ["crates/codebase-run/", "crates/codebase/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/", "design/11-architecture-and-codebase.md", "tests/fixtures/run/", "tests/expect/run/", "docs/run.md", "docs/exec.md", "docs/cli.md"]
risk = "T2"
needs_owner = []
+++

## Objective

`codebase run <target>...` runs the tasks of a plan (MIS-0025) on this machine: in the order of the graph, in parallel up to a bound, each in a process group with a strict environment and the PATH of `codebase exec` (MIS-0023), with a timeout, retries, Ctrl-C, and a summary. There is no cache: every task runs every time. Resources by class are MIS-0027.

## Why

This is the first code of Codebase that runs the user's own commands in numbers, in the background, and that has to stop them. The failures that matter are the ones a unit test of the happy path cannot see: a child that outlives its task, a timeout that kills only the shell, a Ctrl-C that leaves a build running, an environment that carries a secret into a task that did not ask for it. The mission is T2 for that reason.

## Constraints

### Shape

- A new crate `crates/codebase-run`, **pure**: the scheduler as a state machine over a plan (the resolved tasks and edges of `codebase-plan`) and an `Executor` trait (`start(task, attempt) -> Handle`, `poll`/`wait`, `terminate`, `kill`), with no process, no clock of its own (time is passed in) and no thread. Ordering, parallel bound, failure semantics, retries, timeouts and cancellation are decided there and are tested with a fake executor, deterministically. The binary (`crates/codebase/src/run.rs` and neighbours) provides the real executor: it is the only place that spawns processes (`std::process::Command` is allowed there and in tests, as for `exec`). Add the crate to `design/11` §2 in one line, and to `deny.toml` so only the binary uses it (with a matching case in `xtask/src/selftest.rs`, as for `codebase-plan`).
- `codebase run <target>... [--jobs N] [--continue] [--fail-fast] [--kill-grace <duration>] [--platform <id>]`; targets as `codebase plan` reads them; the plan is built and checked first, and a plan error stops everything before any process starts, with the exit code and message of `codebase plan`. `--jobs` defaults to the number of CPUs (`std::thread::available_parallelism`, 1 if unknown). `--kill-grace` defaults to `10s` (a duration as the contract writes them).

### Scheduling

- A task starts when all its `needs` have succeeded and a slot is free. A task takes `resources.cpus` slots (default 1, capped at `--jobs`, so a task asking for more than the machine has still runs, alone). The ready tasks are ordered by the length of the longest chain of dependants below them (the critical path counted in tasks, no durations: there is no history yet), then by project and task name, so the order is the same on the three systems.
- Failure (`design/06` §11): a task that exits non-zero, times out or cannot be started has failed; its dependants are never started and are reported as skipped, naming the task that blocked them. Default: no new task is started after a failure, running ones finish. `--continue`: every task that does not depend on a failure still runs. `--fail-fast`: running tasks are terminated as for a timeout. `--continue` and `--fail-fast` together are a usage error (exit 2).
- `retries = n`: a failed task is run again, up to n more times, immediately; a task that fails and then passes is reported as **flaky** in the summary, in the line of the task and in the totals, and the run still succeeds; a retry is never silent (a line says `attempt 2 of 3`). A timeout counts as a failure of the attempt.
- `timeout`: when it elapses, the task's whole process group gets a termination request, and after `--kill-grace` an unconditional kill. Unix: `SIGTERM` to the group, then `SIGKILL` (the children are started in their own process group). Windows: the process tree is ended with `taskkill /PID <pid> /T /F` at once (no grace; `std` has no job object API and `unsafe` is forbidden; say so in `docs/run.md`).
- Ctrl-C: the first one stops scheduling, asks the running groups to terminate (Unix: `SIGINT` to each group) and waits for them; a second one kills them (`SIGKILL` / `taskkill /F`). The exit code of an interrupted run is 130 (Unix shell convention), on every system, and the summary says what was interrupted.
- A process that outlives Codebase after Codebase is killed (`kill -9`, power) is **not** prevented: `design/06` §11 asks for `PR_SET_PDEATHSIG` and a Windows job object, which need `unsafe` in the code that spawns. This is a documented limit of this mission (`docs/run.md`), recorded in the notebook, not a silent one.

### Process control without `unsafe` (spike S1)

`unsafe_code` is forbidden in the workspace and the only island allowed is the sandbox's pre-exec hook (`design/11` §6), which this mission does not touch. Spike **S1**, first, decides how the binary signals a process group and catches Ctrl-C with no `unsafe` of ours: the expected answer is the `rustix` crate (safe `process::kill_process_group`, `Signal`) for Unix signals and a small, permissive, maintained Ctrl-C handler crate (`ctrlc`, or `signal-hook`) for the handler, both already or soon in the lock (`rustix`, `libc`, `nix`, `windows-sys` are in `Cargo.lock` as transitive dependencies). The spike checks, with `cargo info` and a build: the exact versions to pin (no `^`), that the licences are on the allow list of `deny.toml` (no GPL, AGPL, LGPL), that the API needed is safe, that it builds on the three systems' targets as far as can be checked from here (`cargo check --target` for the installed targets; otherwise say what was not checked), and the cost of the new dependencies. Each new crate goes in `deny.toml` as a ban with `wrappers = ["codebase"]` and a case in the lint self-test. **If no safe way exists for one of the needs, stop and ask** (do not add `unsafe`, do not shell out to `kill`).

### Environment and PATH

- The environment of a task is **strict** (the contract's `[env] mode`, default `strict`): the allowlist of `codebase exec --strict` (MIS-0023; one list, the code is shared, not copied), plus the names in the task's `env.pass` and `env.hashed` (and the `[env]` of the contract) taken from the inherited environment when set, plus the `KEY=VALUE` lines of the files in `env.files` (a file that does not exist is an error naming it; the format is `KEY=VALUE` per line, `#` comments, no quoting rules, no expansion; a line that is not that is an error with its line number). `mode = "loose"` is **refused** by `run` in this mission with an error that says so (the waiver that must justify it is not enforced yet, so Codebase does not run loose silently). Nothing else is inherited.
- PATH of a task: the `bin` directories of the tools of `[toolchain.tools]` first (the code of `exec`, shared), then the system directories of `exec --strict`. A tool of the contract that is not installed is an error naming it and saying to run `codebase setup`; nothing is downloaded. `GOTOOLCHAIN=local` follows the rule of `exec`.
- Command: `run` is split by Codebase's own shell-less parser (argv split on whitespace with `"` and `'` quoting and `\` escapes inside double quotes only, `&&` chains run in sequence and stop at the first failure, leading `NAME=value` words set the environment of the command; no globbing, no `|`, no redirection, no `$` expansion: any of these in a `run` is an error saying to use `script`); `script` is run by `sh -c` on Unix and `cmd /C` on Windows, which the doc states plainly. The working directory is the project directory. `{{ ... }}` templates are not evaluated: a `run` containing one is an error naming the task (MIS-0025 carried it as text).
- `persistent = true` tasks are refused by `run` in this mission (`ready_when` is not implemented); `cache`, `inputs`, `outputs`, `protected` and `network` are carried and ignored (no cache, no sandbox), and `docs/run.md` lists each as "not enforced yet" so nobody reads the contract as stronger than it is.

### Output

- Each line a task writes is printed with a prefix `project#task | `, stdout to stdout and stderr to stderr, a line at a time (an unfinished last line is completed with a newline when the task ends); lines of different tasks never interleave inside a line. Control characters other than tab in a task's output are escaped when printed (an escape sequence from a task must not drive the user's terminal; the raw text is not kept). The summary at the end: one line per task in the order of the plan with its state (`ok`, `failed`, `timed out`, `skipped`, `interrupted`, `flaky`), attempts and duration rounded to 100 ms, then the totals. Durations are the only non-deterministic field of the summary and are kept to one place so tests can mask it.
- Exit codes: 0 every task succeeded (flaky included); 1 a task failed, timed out or was skipped, or the plan has an error; 2 invalid contract or usage; 4 environment (a tool not installed, a command not found, no home, the clock); 130 interrupted.
- Error codes from the first free `CBK-` number (grep the crates and `docs/*.md`; the highest so far is CBK-0526 after MIS-0025), each described once in `docs/run.md`, messages by DEC-0039.
- Rust rules of `AGENTS.md`; new third-party dependencies only those S1 settles; no `unsafe`.
- CI portability lessons of the previous missions apply: no shared test helper unused on a platform (`dead_code` under `-D warnings`), imports used by `#[cfg(unix)]` code inside it, `drop` of a Copy value is an error, a parameter used only on Unix takes `#[cfg_attr(not(unix), expect(unused_variables, reason = ...))]`, short temp paths, goldens with LF only, no `#!/bin/sh` fixtures: fixture tasks run copies of the test binary re-run on a named test (as `exec`'s fixture tools do), which can print, exit with a code, sleep, ignore `SIGTERM`, spawn a grandchild and write a file.

## Spikes

S1, process control without `unsafe`, as above. Its result (versions, licences, API, what could not be checked) goes in the Log before J2.

## Out of scope

The cache, hashing, inputs and outputs, `--affected`, workflows, the resource broker and the `heavy` class (MIS-0027), `persistent` tasks, a daemon, `codebase watch`, a terminal UI, log files, remote execution, the sandbox, killing children when Codebase itself is killed.

## Context

`design/06` §2, §3, §10, §11, §14; `design/05` §6; `design/02` §3.7, §3.8; MIS-0023 (`exec`, strict environment, `docs/exec.md`), MIS-0025 (`docs/plan.md`); DEC-0006, DEC-0008, DEC-0020, DEC-0021, DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the scheduler decides right | `cargo nextest run -p codebase-run`: with a fake executor, the start order equals the critical-path order of the golden; the parallel bound and `resources.cpus` are never exceeded (checked at every step); a task needing more cpus than `--jobs` runs alone; a failure stops new starts by default, `--continue` runs the independent branches and skips only the dependants (naming the blocker), `--fail-fast` terminates the running tasks; retries give `flaky` for fail-then-pass and `failed` after the last attempt; a timeout asks for termination and then kill after the grace; cancellation twice kills; the same input gives the same event sequence |
| J2 | the processes are really stopped | `cargo nextest run -p codebase --test run_signals`: on Unix a task that spawns a grandchild is timed out and **both** are gone (the grandchild would write a file after the timeout); a task that ignores `SIGTERM` is killed after `--kill-grace`; `SIGINT` sent to `codebase run` stops scheduling, terminates the running group and exits 130; a second `SIGINT` kills a task that ignores the first; on Windows the timeout test uses `taskkill` and the others skip with a message; no test leaves a process behind (each test checks, and fails, if one remains) |
| J3 | the environment is strict and the run reports | `cargo nextest run -p codebase --test run_env --test run_cli`: a task sees exactly the allowlist, its `pass` and `hashed` names and its env files, and nothing else (a canary variable and a fake secret in the parent are absent, also from `script` tasks); PATH is the tools then the system directories; `loose`, `persistent`, a `{{ }}` template, a `|` or `$` in `run` and a missing env file each give their error with nothing started; output prefixes, escaping of control characters and the summary equal `tests/expect/run/*.txt` (durations masked); exit codes 0, 1, 2, 4 and 130 as stated; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

S1 finds no safe way to signal a process group or catch Ctrl-C without `unsafe` of ours or a shell-out to `kill`. A needed dependency is not permissive. Starting a task in its own process group needs more than `std`'s `CommandExt::process_group` and the S1 crates. The strict environment of `exec` cannot be shared without changing its behaviour (record it and ask).

## Log
