# Running the tasks: `codebase run`

`codebase run <target>... [--jobs N] [--continue] [--fail-fast] [--kill-grace <duration>] [--platform <id>] [--affected --base <rev>] [--observe [--observe-report <file>]]` runs the tasks of the plan of the targets (`docs/plan.md`) on this machine: in the order of the graph, in parallel up to a bound, each in its own process group with a strict environment and the PATH of `codebase exec` (`docs/exec.md`), with a timeout, retries, Ctrl-C, and a summary (`design/06` sections 3 and 11). There is no cache: every task runs every time.

It runs at the root of the repository. The targets are read as `codebase plan` reads them, and the plan is built and checked first: a plan error stops everything before any process starts, with the message and the exit code of `codebase plan`. Then every check below is made for every task, each problem is said, and only when there is none does a task start.

The decisions (which task starts when, failures, retries, timeouts, Ctrl-C) are made by the crate `codebase-run`, a state machine over the plan with no process, no clock and no thread of its own; the binary gives it the processes.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `--jobs N` | the number of CPUs (`available_parallelism`, 1 when unknown) | the slots the running tasks share; at least 1 |
| `--continue` | | after a failure, every task that does not depend on it still runs |
| `--fail-fast` | | after a failure, the running tasks are terminated as for a timeout |
| `--kill-grace <duration>` | `10s` | the time between a termination request and the kill; a duration as the contract writes them (`500ms`, `10s`, `5m`, `1h`) |
| `--platform <id>` | the machine's | the platform whose installed tools go on PATH |
| `--affected --base <rev>` | | only the tasks the change from the merge base of `<rev>` and `HEAD` to the working tree can reach, and the tasks they need (`docs/plan.md`, "Affected tasks") |
| `--observe` | | report the files each task wrote outside its outputs, the tasks one at a time (`docs/observe.md`) |
| `--observe-report <file>` | | with `--observe`, also write that report as JSON (`docs/observe.md`) |

`--continue` and `--fail-fast` together are a usage error (exit 2).

With `--affected --base <rev>`, the plan is the plan of `codebase plan <target>... --affected --base <rev>`: the affected tasks the targets select and the tasks they need, which run too, affected or not (there is no cache yet: their outputs must be made). The change is analysed before any task starts, and everything below applies to that plan as to any other: order, slots, environment, failures, summary. No affected task: the summary of no task (`0 tasks: ...`), exit 0. A shallow clone that lacks the base or the merge base (CBK-0701), unrelated histories (CBK-0703) and a change `git` cannot read (CBK-0704) stop the run with exit 4 before anything starts, a base that names no commit (CBK-0702) with exit 2; never a fallback to every task or to none. `--affected` and `--base` go together: one without the other is a usage error (exit 2).

## Order and slots

A task starts when every task it needs has succeeded and its slots are free. A task takes `resources.cpus` slots (1 when not set, at most `--jobs`: a task asking for more than the machine has still runs, alone). The ready tasks are taken by the length of the longest chain of tasks that depend on them (counted in tasks: there is no history of durations yet), then by project, then by name, so that the order is the same on every system. The first ready task that does not fit waits for its slots, and no task behind it passes it: a task that needs every slot is not starved by smaller ones.

A task whose `resources.class` is named also takes a slot of that class, shared by every `codebase run` of the machine, immediately before it starts (`docs/resources.md`). When every slot of its class is held, it waits without its slots of `--jobs` (the tasks behind it may pass it), asks again every 200 ms, and says so once and then every 30 s: `codebase: <task>: waiting for slot <class> (held by pid <pid> (as last recorded), worktree <name>, task <task>, <time>)`, the holder being a hint read from a file (`docs/resources.md`). Its timeout starts when it runs. Ctrl-C, `--fail-fast` and a failure without `--continue` skip it at once, with the reason `waiting for slot <class>`. It keeps the slot across its retries and releases it when it has ended, however it ended.

## Failures, retries, timeouts

A task that exits with a status other than 0, is stopped by a signal, times out, or cannot be started has failed. Its dependants never start, and the summary names the task that blocked them. Then:

- by default, no new task starts; the running ones finish (their retries included);
- with `--continue`, every task that does not depend on a failure still runs;
- with `--fail-fast`, the running tasks are terminated as for a timeout and reported `interrupted`.

`retries = n`: a failed task is run again at once, up to n more times (a task that could not be started is retried after 100 ms, doubling up to 5 s, so that a start that keeps failing neither spins nor misses a Ctrl-C), and every retry is announced (`codebase: <task>: attempt 2 of 3 (attempt 1: exit 1)`). A task that fails and then passes is `flaky`, in its line and in the totals, and the run still succeeds. A timeout is a failure of the attempt.

`timeout`: when it elapses, the task is asked to stop and, after `--kill-grace`, killed:

- Unix: `SIGTERM` to the task's process group, then `SIGKILL` to the group. Every process of a task is started in its own group, so its children are reached too.
- Windows: the process tree is ended at once with `taskkill /PID <pid> /T /F`: there is no grace. A termination request that the task could answer needs a job object, which `std` does not give and which needs `unsafe` code, forbidden in Codebase.

On Unix, when the first process of a group exits, what is left of its group (a child started in the background) is killed before that process is reaped: no child outlives its task, and none holds its output open. A process that leaves its group (`setsid`) is not reached. On Windows, children left by a task that exited are not ended. A task that ended on its own is read to the end of its output, however slowly Codebase's own output is read. When the output of a process that exited stays open with nothing read from it for 2 seconds while Codebase is free to read it (a process that left its group holds it), or, for a task that was asked to stop (a timeout, `--fail-fast`, Ctrl-C), 2 seconds after its exit, the task ends without the rest of its output, which is read and dropped.

## Ctrl-C

The first Ctrl-C stops scheduling, asks the running tasks to stop (Unix: `SIGINT` to each group; Windows: the console has already given it to them) and waits for them, however long. A second one kills them (`SIGKILL` to each group; Windows: `taskkill /T /F`). The tasks that were running are `interrupted`, those that had not started are `skipped`, a retry that was waiting is not run, and the exit status is 130 on every system.

On Unix, `SIGTERM` and `SIGHUP` sent to `codebase run` (a `kill`, a closed terminal) are taken as a Ctrl-C: the first asks the groups to stop with `SIGINT` and waits, a second of any of the three kills them, and the exit status is 130. The tasks run in their own groups, so a signal sent to Codebase's group alone, or the hangup of a terminal, would not reach them otherwise. `SIGQUIT`, `SIGKILL` and any other signal are not caught: `SIGKILL` cannot be, and leaves the tasks running. On Windows, which console events the handler catches besides Ctrl-C (closing the console, logging off) was not checked.

Once every task has ended, Codebase only waits for its output to be written. If nobody reads it (a pipe whose reader stopped), a Ctrl-C, `SIGTERM` or `SIGHUP` ends Codebase at once, with the exit status the run had (130 only if the run itself was interrupted before): what was not written yet is lost, and nothing more is printed.

A process that outlives Codebase when Codebase itself is killed (`kill -9`, a power loss) is not stopped: `design/06` section 11 asks for `PR_SET_PDEATHSIG` on Linux and a job object on Windows, both of which need `unsafe` code where the process is started. That is a limit of this version.

## Environment

The environment of a task is strict: `[env] mode = "loose"`, in the contract or in a task's `env`, is refused (CBK-0527), since the waiver that must justify it is not enforced yet. A task's environment is, in this order, a later value replacing an earlier one of the same name:

1. the allowlist of `codebase exec --strict` (`docs/exec.md`): `HOME`, `USERPROFILE`, `TMPDIR`, `TEMP`, `LANG`, `TERM`, `CI`, the proxy variables and every `CODEBASE_*` variable, and on Windows only the Windows names below, when set in Codebase's environment; the same list, the same code;
2. the names of `pass` and `hashed` of `[env]`, then of the task's `env`, taken from Codebase's environment when they are set there;
3. the variables of the files of `files` of `[env]`, then of the task's `env`;
4. for a `run`, the `NAME=value` words before its command;
5. `PATH`, and `GOTOOLCHAIN=local` when the contract has a `go` entry, as `exec` sets them: a `pass` name, a file or a word cannot change them (`pass = ["PATH"]` has no effect).

Nothing else is inherited. On Windows, names are compared without case.

On Windows, a task also keeps what Windows needs to start a program (MIS-0030), the list of `docs/exec.md`, which gives the evidence for each name:

| Name | Why |
| --- | --- |
| `SystemRoot` | without it Node (and so npm and npx) aborts at start-up, exit 134: the system cannot load its cryptography provider (Windows CI runner, job 142008774371) |
| `WINDIR`, `PATHEXT` | kept so that the delegate rules keep what they passed before MIS-0030 (owner decision, 2026-11-30); not shown to be needed by Node or npm (diagnostic job 142008774371) |
| `TEMP`, `TMP` | the temporary directory of a Windows program is the first of `TMP`, `TEMP`, `USERPROFILE` and the Windows directory that is set (Microsoft, GetTempPath) |

On Unix (Linux, macOS) the environment of a task is unchanged: these names are not kept there (`TEMP` excepted, which the allowlist of every system has). Like the rest of the allowlist they are passed, not hashed.

An environment file is a path relative to the root of the repository (a leading `/` also means the root; `..` and absolute paths are refused), read when the run starts. It is `KEY=VALUE` per line: `KEY` is letters, digits and `_`, not starting with a digit; `VALUE` is everything after the first `=`, as written, with no quoting rules and no expansion. Empty lines and lines starting with `#` are skipped, and a CR before the end of a line is dropped. A line holding a NUL character is not a valid line: no environment can hold one. A file that does not exist or cannot be read is CBK-0531; a line that is not that is CBK-0532, with its number.

## PATH

The PATH of a task is the `bin` directories of the tools of `[toolchain.tools]`, found as `codebase exec` finds them (the same code), then the system directories of `exec --strict` (`/usr/bin`, `/bin`; Windows: `%SystemRoot%\System32`). A tool that is not installed is an error naming it and saying to run `codebase setup` (CBK-0497); a tree that is not the lock's is CBK-0507. Nothing is downloaded or installed. A contract with no tool needs no store and no lock.

## Commands

The working directory of a task is its project's directory.

`run` is split by Codebase's own parser, with no shell:

- words are separated by spaces and tabs; `'...'` keeps everything as it is; `"..."` keeps everything but `\"`, `\\`, `` \` `` and `\$`, which give the character; outside double quotes `\` is a character (a Windows path is written as it is);
- `&&` chains commands: they run one after the other, each a process in its own group, and the chain stops at the first that fails;
- leading `NAME=value` words (`NAME` unquoted) set the environment of their command only;
- anything a shell would act on is refused, with a message saying to use `script` (CBK-0530): outside quotes `|`, `;`, `&`, `<`, `>`, `(`, `)`, `$`, a backquote, `*`, `?`, `[`, a new line, and `~` or `#` at the start of a word; inside double quotes `$` and a backquote. A quote left open and an empty command are refused too. No globbing, no pipe, no redirection, no `$` expansion.

A program written as a path (it holds `/`, or `\` on Windows) is run from the project's directory and is not looked for before the task starts (a task it needs may make it). Any other program is looked for on the task's PATH, as `exec` looks (with `PATHEXT` on Windows), for every task before any task starts: one that is not there is CBK-0533 (exit 4). A program that is found and that the system refuses to start fails its task (CBK-0534).

`script` is run by `sh -c -- '<script>'` on Unix (`--` ends the options of `sh`, so a script starting with `-` is a script) and by `cmd /D /S /C "<script>"` on Windows, `sh` and `cmd` being looked for on the task's PATH like any program: it is a real shell, with the shell's own rules.

A `run` or a `script` that holds `{{` is refused (CBK-0529): templates are not evaluated, and a template would be run as its text.

## Workflows

`codebase run <workflow>` runs the plan of the workflow (`docs/plan.md`): every task its steps select, each once, and the tasks they need, as one graph, with everything above (the strict environment, the slots, `--continue`, `--fail-fast`, the timeouts and retries, the output and the summary). A step is not run before or after another: only the `needs` of the tasks order them, and a failing step fails the run as any failed task does. Targets may mix workflows and tasks.

The built-in step `codebase:check` is a task with no project, id `codebase:check`: the running `codebase` binary itself (the path the system gives for this process, not a `codebase` looked for on the PATH), with the one argument `check`, no shell, at the root of the repository. It is Codebase's own subcommand, not a task of the repository, so it runs with the environment and the PATH that `codebase run` itself received, exactly as a `codebase check` typed in its place would: the strict environment of the tasks (the allowlist, `[env]`, the PATH of the tools and the system directories) does not apply to it. Under the strict PATH, Windows would have no `git` (`%SystemRoot%\System32` holds none), and `codebase check` needs it (orchestrator decision, 2026-11-30, under the owner's standing delegation, over the words "under the strict environment of the run" of MIS-0033). It has no timeout, no retry and no class, takes one slot, needs nothing and nothing needs it; its lines are prefixed `codebase:check | `, and `codebase check`'s exit code is its own (1 when the repository does not conform, 2 an invalid contract, 4 the environment), so it fails like a task that exits with that code: by default no new task starts after it fails (the rule for any failure above, not a `needs`), and with `--continue` the others run. Among the tasks ready at the start with chains of the same length, it starts first (it has no project).

Ordering between steps, `matrix`, `when` and the other forms of `design/06` section 14 are not supported; `codebase:check` is the only built-in step.

## Observe

`codebase run --observe` takes a snapshot of the working tree before and after each task, runs the tasks one at a time, and reports after the summary every file a task created, modified or removed outside its declared `outputs`; `--observe-report <file>` also writes it as JSON. It never changes the exit code. `docs/observe.md` says what it sees, its bounds and its limits.

## What is carried and not enforced yet

| Field | In this version |
| --- | --- |
| `persistent = true` | refused (CBK-0528): `ready_when` is not implemented |
| `cache`, `inputs`, `outputs` | not enforced yet: there is no cache, every task runs every time |
| `protected` | not enforced yet: nothing is restored before a task |
| `network` | not enforced yet: there is no sandbox |
| `resources.memory` | not enforced yet: `resources.cpus` and `resources.class` count (`docs/resources.md`), declared memory does not |
| `ready_when` | not enforced yet |

Nobody should read the contract as stronger than this.

## Output

Each line a task writes is printed as `<project>#<task> | <line>`, its standard output to standard output and its standard error to standard error, a whole line at a time: the lines of two tasks never mix inside a line. A last line without an end of line is printed when the task ends; a line longer than 64 KiB (65 536 bytes of the task's output) is printed in parts of at most that size, each cut before a byte that continues a UTF-8 character, so that no character is split (bytes that are not UTF-8 are cut at 65 536); a CR before the end of a line is dropped; an empty line is `<project>#<task> |`. Every control character but the tab is written `\u{..}`: an escape sequence of a task cannot drive the terminal, and the raw text is not kept.

Codebase's own lines go to standard error and start with `codebase: `: a failed attempt, a retry when it starts, a timeout and the termination request, the kill of a process that still ran, a Ctrl-C.

Everything is written by one thread of its own, never by the scheduler, from one queue in the order it was queued: the lines of the tasks to standard output or error, Codebase's own lines, the summary. Each line is written whole, and only by that thread: the lines of two tasks never mix inside a line, also when both streams go to one pipe (`2>&1`). The order between lines of different tasks is the order in which their lines were read. The summary is queued once every task has ended, so it comes after every line of the tasks (but the lines dropped from a task that ended without the rest of its output, above). When one stream blocks (a terminal or a pipe that does not read), the writer blocks, and nothing more is written to either stream until it moves again; timeouts, Ctrl-C and the start of other tasks go on.

The lines of the tasks wait in the queue up to 1 MiB (each line counted with 64 bytes more); when it is full, the threads that read the tasks wait, and so do the tasks, on their pipes: a task that prints fast cannot fill the memory. Codebase's own lines do not wait: past 1 MiB of them in the queue they are dropped, and once there is room again (or at the end) one line says `codebase: N lines dropped because the output was not read`. A write that fails (a closed pipe, as with `| head`) is ignored: the tasks go on, and the exit status is the run's.

The summary, on standard output, has one line per task in the order of the plan, then the totals:

```text
failed      packages/a#broken  1 attempt: exit 3  0.1s
skipped     packages/a#blocked  needs packages/a#broken, which failed  0.0s
ok          packages/a#fine  1 attempt  0.1s
flaky       packages/a#flaky  2 attempts, attempt 1: exit 1  0.2s
timed out   packages/a#slow  1 attempt  0.2s
5 tasks: 1 ok, 1 flaky, 1 failed, 1 timed out, 1 skipped, 0 interrupted
```

The built-in steps of a workflow come first, then the tasks. The state (`ok`, `flaky`, `failed`, `timed out`, `skipped`, `interrupted`), the id, the attempts and how the last failed one ended, or why the task did not start, then the duration from the start of the first attempt to the end of the last, rounded to 100 ms. The duration ends each line and is the only field that changes from run to run, but for the wait of a task that waited for a slot of its class: `1 attempt, waited 4.1s for slot heavy`, and `not started: interrupted while waiting for slot heavy` for one skipped while it waited (`docs/resources.md`). An interrupted run ends with `interrupted: Ctrl-C stopped the run`.

## Exit codes

| Exit | Meaning |
| --- | --- |
| 0 | every task succeeded (a flaky one included) |
| 1 | a task failed, timed out or was skipped, the plan has an error, or a manifest of `tools/` is invalid |
| 2 | `codebase.toml` or `codebase.lock` is invalid (a problem of a workflow, CBK-0539, included, also one that only the merge of the layers of `extends` shows), the contract asks for what this version refuses (CBK-0527 to CBK-0532, CBK-0535), a class name that is not valid (CBK-0536), `$CODEBASE_HOME/config.toml` is invalid (CBK-0537), `--base` names no commit (CBK-0702), or a usage error |
| 4 | the environment: a tool not installed or not the lock's, a command not on the PATH of its task, no home of the store, the clock, the Ctrl-C handler cannot be installed; with `--affected`, a shallow clone without the base or its merge base (CBK-0701), unrelated histories (CBK-0703), a change `git` cannot read (CBK-0704) |
| 130 | interrupted by Ctrl-C, or (Unix) by `SIGTERM` or `SIGHUP` |

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are `CBK-0527` to `CBK-0535`, in `codebase_run::codes`.

- CBK-0527: `mode = "loose"` in `[env]` or in a task's `env`: `codebase run` runs tasks with a strict environment only, since the waiver that must justify a loose one is not enforced yet. List the variables in `pass`.
- CBK-0528: a task is `persistent = true`, which `codebase run` does not run yet. Start it yourself, or remove `persistent`.
- CBK-0529: the `run` or the `script` of a task holds a `{{ ... }}` template, which is not evaluated. Write the value in the command.
- CBK-0530: a `run` that the shell-less parser refuses: shell syntax (a pipe, a redirection, `$`, a glob...), a quote left open, an empty command. Use `script` for a shell script.
- CBK-0531: an environment file of `env.files` does not exist, cannot be read, is not valid UTF-8, or is not a relative path inside the repository. Create the file, or remove it from `files`.
- CBK-0532: a line of an environment file is not `KEY=VALUE`, or holds a NUL character; the message has its number. Write it as `KEY=VALUE`, or start it with `#`.
- CBK-0533: the program of a task is not on the task's PATH; the message names that PATH. Add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine.
- CBK-0534: the program of a task was found and could not be started (not a program of this system, no permission). The task has failed.
- CBK-0535: the `run` or the `script` of a task holds a NUL character, which no command line can hold; nothing is started. Remove it.

## Limits

- No cache, no inputs or outputs, no sandbox, no memory accounting, no persistent tasks: above. Resource classes and their limits: `docs/resources.md`.
- A process that outlives Codebase when Codebase is killed is not stopped (no `PR_SET_PDEATHSIG`, no job object: they need `unsafe`).
- Workflows: the form of `design/02` only (a list of string steps, one graph); `codebase:check` runs with Codebase's own environment, not the strict one (above).
- Windows: no grace before a kill, a Ctrl-C reaches the tasks through the console rather than from Codebase, and children left by a task that exited are not ended. The Windows and macOS behaviours are checked by CI only.
