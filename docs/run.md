# Running the tasks: `codebase run`

`codebase run <target>... [--jobs N] [--continue] [--fail-fast] [--kill-grace <duration>] [--platform <id>] [--affected --base <rev>] [--json <file>] [--annotate github] [--plain] [--report-md <file>] [--checks github] [--observe [--observe-report <file>]] [--cache [--summarize] | --no-cache]` runs the tasks of the plan of the targets (`docs/plan.md`) on this machine: in the order of the graph, in parallel up to a bound, each in its own process group with a strict environment and the PATH of `codebase exec` (`docs/exec.md`), with a timeout, retries, Ctrl-C, and a summary (`design/06` sections 3 and 11). There is a local cache, on by default (DEC-0066; `--no-cache`, or `[cache] enabled = false` in the configuration, turn it off): a task whose key was stored does not run, its outputs are restored and its logs replayed (`docs/cache.md`); with the cache off every task runs every time, and nothing in the output changes.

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
| `--json <file>` | | also write the run as a `codebase-run/1` document to `<file>` ("The run as JSON", below) |
| `--annotate github` | | after the summary, print the flaky tasks and tests as GitHub Actions workflow commands ("Annotations", below); `github` is the only value, any other is a usage error (exit 2) |
| `--plain` | | never redraw the steps of a workflow in place: one line when a step starts and when it ends ("A workflow as checks", below) |
| `--report-md <file>` | | append the final block of a workflow run as Markdown to `<file>`, for the step summary of GitHub Actions ("A workflow as checks", below) |
| `--checks github` | | post one completed check run per step instance to the GitHub Checks API (`docs/ci.md`); `github` is the only value, any other is a usage error (exit 2) |

`--continue` and `--fail-fast` together are a usage error (exit 2).

With `--affected --base <rev>`, the plan is the plan of `codebase plan <target>... --affected --base <rev>`: the affected tasks the targets select and the tasks they need, which run too, affected or not (unless the cache restores them, `docs/cache.md`, their outputs must be made). The change is analysed before any task starts, and everything below applies to that plan as to any other: order, slots, environment, failures, summary. No affected task: the summary of no task (`0 tasks: ...`), exit 0. A shallow clone that lacks the base or the merge base (CBK-0701), unrelated histories (CBK-0703) and a change `git` cannot read (CBK-0704) stop the run with exit 4 before anything starts, a base that names no commit (CBK-0702) with exit 2; never a fallback to every task or to none. `--affected` and `--base` go together: one without the other is a usage error (exit 2).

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

`codebase run <workflow>` runs the plan of the workflow (`docs/plan.md`): every task its steps select, each once, and the tasks they need, as one graph, with everything above (the strict environment, the slots, `--continue`, `--fail-fast`, the timeouts and retries, the output and the summary). A step written as a string is not run before or after another: only the `needs` of the tasks order them, and a failing step fails the run as any failed task does. A step written as a table with `needs` is a barrier (DEC-0057, `docs/plan.md`): no task of it starts before every step it needs has ended and passed, whatever the tasks' own `needs`. A step is a node with no process, no slot and no timeout of its own; it ends when its tasks have. Its state is, in this order, `cancelled` (the run was interrupted), `failure` (a task of it failed, or, for a gate, a step it needs did not pass), `timed_out`, `skipped`, `success`. It counts as passed when it is `success` or when it is skipped because no task of it is affected (`--affected`); a step skipped because it was blocked, or after a failure, does not. A task that never starts because a step it waits for did not pass is `skipped` and the summary says `needs step fmt, which failed`; a gate (`targets = []`) runs nothing and takes the state of the steps it needs. `--continue`, `--fail-fast` and Ctrl-C act on the tasks as before. A task that is in no step and is pulled in only by the `needs` of a task is not held by the barriers of the steps: it starts as soon as its own `needs` have passed. A workflow of strings runs and prints exactly as it did. Targets may mix workflows and tasks.

The built-in step `codebase:check` is a task with no project, id `codebase:check`: the running `codebase` binary itself (the path the system gives for this process, not a `codebase` looked for on the PATH), with the one argument `check`, no shell, at the root of the repository. It is Codebase's own subcommand, not a task of the repository, so it runs with the environment and the PATH that `codebase run` itself received, exactly as a `codebase check` typed in its place would: the strict environment of the tasks (the allowlist, `[env]`, the PATH of the tools and the system directories) does not apply to it. Under the strict PATH, Windows would have no `git` (`%SystemRoot%\System32` holds none), and `codebase check` needs it (orchestrator decision, 2026-11-30, under the owner's standing delegation, over the words "under the strict environment of the run" of MIS-0033). It has no timeout, no retry and no class, takes one slot, needs nothing and nothing needs it; its lines are prefixed `codebase:check | `, and `codebase check`'s exit code is its own (1 when the repository does not conform, 2 an invalid contract, 4 the environment), so it fails like a task that exits with that code: by default no new task starts after it fails (the rule for any failure above, not a `needs`), and with `--continue` the others run. Among the tasks ready at the start with chains of the same length, it starts first (it has no project).

A step with a `matrix` or a `when` (`design/06` section 14, DEC-0058) runs as its plan says (`docs/plan.md`, "`matrix` and `when`"): each instance is a step of its own, the task instances of a literal axis are tasks of their own (`a#test[target=x86]`) and each sees `CODEBASE_MATRIX_<AXIS>=<value>`, set after every other source, and no other `CODEBASE_MATRIX_*`: one of Codebase's own environment reaches no task. An instance whose `when` is false, or whose platform is not the run's (`--platform`, the machine's by default), is skipped when the plan is made, before any task starts: it is reported as skipped with `reason` `when` or `platform`, it never waits for the steps it needs, and it counts as passed, so the steps that need it run and a gate over it passes. `codebase:check` is the only built-in step.

## A workflow as checks

When a target is a workflow with at least one step written as a table or one `needs`, the run is reported as checks (DEC-0059, MIS-0052): one line per step instance, `<mark> <workflow> / <step>  <phrase>`, as the checks of a pull request read. A run of tasks, and a workflow of strings only, print exactly what they printed before: no live block, no transition line, no final block, and no `steps` in the run JSON, because the plan has no step graph for them (`docs/plan.md`). A workflow of strings is still reported where it is asked to be (MIS-0060): with `--report-md` and `--checks github`, each string step is one check, named `<workflow> / <step text>`, whose tasks are the tasks that string selects in the plan (a task two strings select is in both), with the states, words and limits below; its terminal output and its JSON stay those of a run without the flags. The marks and the phrases:

| Mark | Phrase |
| --- | --- |
| `.` | `queued`, or `waiting for <steps>` while a step it needs has not ended |
| `*` | `in progress: <done> of <total> tasks, <duration>` |
| `✓` | `successful in <duration>` (`successful` for a gate), `successful in <duration> (flaky)` when a task passed on a retry |
| `✗` | `failing after <duration>: <task> <how it ended>`, `timed out after <duration>: <task>`, and for a gate `failing: <step> <word>`, where the step is the one that started the chain of blocks and the word is its conclusion (`failure`, `timed_out`, `cancelled`) |
| `-` | `skipped: <reason>`: `when is false`, `not affected`, `platform <id>`, `blocked by <step or task>` (behind skipped steps: `blocked by lint (fmt failure)`, naming the failed step or task at the start of the chain), `after a failure` |
| `!` | `cancelled`, or `cancelled after <duration>` (Ctrl-C, `--fail-fast`) |

Every text that comes from the contract or the plan has its control characters written `\u{..}`, as the task lines have; nothing a task printed is in the report. The durations are rounded to 100 ms.

**Live mode** is on when, and only when, standard output is a terminal, the system is Unix, `TERM` is set and is not `dumb`, and `--plain` is not given. The block of step lines is then the last thing on the screen: the one thread that writes erases it (the ANSI sequences for cursor up, `ESC [ 1 A`, and erase line, `ESC [ 2 K`, and no other), writes the lines of the tasks, and draws it again, at most 10 times a second and, while a step is in progress, once a second for its duration. The scheduler never draws: it hands the writer the latest frame. The width is `COLUMNS` when it is a positive number, else 80, and each line is cut to one column less (columns, not characters: a wide character takes two, a combining one none), so that a redraw never wraps. The block has at most as many lines as `LINES` (else 24) minus one: with more instances, the lines of those not done come first, then the last ones done, in the order of the plan, and a last line says `... n more`; the final block always lists every instance. A plan of more than 100 instances is handed to the writer at most once every 25 ms. Colour (green, red, yellow, cyan, dim for the marks) is on unless `NO_COLOR` is set and not empty, and `CLICOLOR_FORCE` set to anything but `0` turns it on again; without colour the marks and the words stay. The block is erased for good before the summary of the tasks. A debug build also takes live mode when `CODEBASE_TEST_TERMINAL=1` (for the tests); a release build does not read that variable.

**Anywhere else** (a pipe, a file, `--plain`, a system that is not Unix), no escape sequence is written: one line on standard error when an instance starts, `codebase: <workflow> / <step>: in progress`, and one when it ends, `codebase: <workflow> / <step>: <phrase>`, in the order of the events.

After the summary of the tasks, on standard output, the last thing written in both modes, the **final block**: one line per instance, in the order of the plan, and a line of totals, `3 checks: 3 successful, 0 failing, 0 skipped, 0 cancelled`. A flaky instance counts as successful; a skipped one counts as skipped, whatever its reason.

```text
✗ ci / build  failing after 0.1s: packages/a#build exit 3
- ci / test  skipped: blocked by build
✗ ci / ready  failing: build failure
3 checks: 0 successful, 2 failing, 1 skipped, 0 cancelled
```

The workflow `check` of the layer `rust` (1.3.0) is such a graph: `codebase:check`, `fmt`, `clippy` and `test` with no order between them, and a gate `checks` that needs the four, written as

```toml
[workflows.check]
steps = [
  "codebase:check",
  "fmt",
  "clippy",
  "test",
  { id = "checks", targets = [], needs = ["codebase:check", "fmt", "clippy", "test"] },
]
```

`codebase run check` starts the four together (up to `--jobs`), the gate is `success` when all four are, `failure` when one is not; with `--continue` the others still end when `fmt` fails. `clippy` and `test` declare no `outputs`: `target/` is cargo's incremental state, shared by every crate, not their result. The generated `check.yml` runs this with `--report-md` and `--checks github` (`docs/ci.md`).

`--report-md <file>` appends to `<file>` (created when absent) the Markdown of the final block: a heading `### <workflow>` per workflow of the targets, then a table with the columns mark, check, conclusion, duration and detail, one row per instance. It is how `$GITHUB_STEP_SUMMARY` is written: nothing else of the file is read or changed, and a second run appends a second report. The Markdown escapes what GitHub would interpret in the text it takes from the plan (never a task's output): `&`, `~`, `@`, a `#` that starts a word, the `:` of `://` and the `.` of a `www.` (so that a bare URL is no link), and the characters of Markdown tables; the titles and summaries of `--checks github` are escaped the same way (MIS-0065). With graph and string workflows among the targets, the rows follow the order of the targets. A report past 1,000,000 bytes (a step summary holds 1 MiB, F11 of `research/github-reporting-limits.md`, and other steps of the job write to it too) is cut at a row, and its last row says `N more checks not shown`; a limit smaller than the first heading and that row still gives both, never an empty report; a debug build reads the limit from `CODEBASE_TEST_REPORT_MD_LIMIT` for its tests. When the file does not end with a newline, one is written first, so that the heading starts a line: that last byte is the one thing read, through a separate read-only open whose failure (a file that may be written and not read, a device such as `/dev/null`) counts as a newline, and the file itself is opened for appending only (MIS-0060). A file that cannot be opened for appending is one warning on standard error, CBK-0552, and changes nothing else: the summary, the final block and the exit code are those of a run without the option. With no workflow among the targets, nothing is written.

The exit code is the run's, whatever the reporting does.

## Observe

`codebase run --observe` takes a snapshot of the working tree before and after each task, runs the tasks one at a time, and reports after the summary every file a task created, modified or removed outside its declared `outputs`; `--observe-report <file>` also writes it as JSON. It never changes the exit code. `docs/observe.md` says what it sees, its bounds and its limits.

## What an engine said

A task an engine made (`docs/capabilities.md`, "An engine as a task") has its output read after each attempt, and after a hit from the replayed log. The diagnostics are printed after the summary, grouped by task, as `codebase check` prints a finding, and written in the run JSON. A parse error is CBK-0661; the task is still what its exit code says, so the report never turns a pass into a fail or the reverse.

Before any task starts, `codebase run` writes the config each engine task renders (`docs/capabilities.md`, "Rendering the settings") under `.codebase/engines/<engine>/<digest>/`, each file whole, by a rename, and not at all when a regular file with the same bytes is already there. A directory of that path that is a link, or a file that cannot be written, stops the run before any task with exit 4.

## The run as JSON

With `--json <file>`, the run is also written to `<file>` as a `codebase-run/1` document (`schema/codebase-run-1.json`, generated from the types of `codebase_run::document` by `cargo run -p codebase-run --example generate-run-schema`). It is written once the run has started, whatever its end (a failed task, a timeout, a Ctrl-C), after the last task has ended and before the summary is printed, atomically: to a temporary file next to it, then renamed over it (`docs/store.md`). On a plan or contract error, or any error before a task can start, nothing is written and an existing file is left as it is. A file that cannot be written is said on standard error (CBK-0565) and changes neither the summary nor the exit code. The text output, the summary and the exit codes are the same with and without `--json`.

The document has:

- `schema` (`codebase-run/1`), `targets` as they were given, `exit_code`, `interrupted`, and `totals`, the totals of the summary (`tasks`, `ok`, `flaky`, `failed`, `timed_out`, `skipped`, `interrupted`);
- `tasks`, one entry per line of the summary, in its order (the built-in steps first, with no `project`): `id`, `project`, `task`, `state` (`ok`, `flaky`, `failed`, `timed_out`, `skipped`, `interrupted`, `stopped`), `attempts` (0 for a skipped task, and for a task restored from the cache: `ok` with 0 attempts and `cache.status` `hit`, so a reader that takes the first attempt of an `ok` task must look at `cache` first), `ends` (for each attempt, its number and how it ended: `{"kind": "ok"}`, `{"kind": "exit", "code": n}`, `{"kind": "signal", "signal": n}`, `{"kind": "failed", "detail": "..."}`, `{"kind": "timed_out"}`, `{"kind": "stopped"}`, `{"kind": "not_started", "reason": "..."}`), `skipped` for a task that did not start (`{"reason": "blocked", "by": "<task>"}`, `{"reason": "after_failure", "by": "<task>"}`, `{"reason": "after_interrupt"}`), `duration_ms`, `ready_ms` (only for a service that became ready: the time from its start to ready), `waited_ms` and `waiting_for` when it waited for a slot of its class, and `tests` only when the task has `reports` (below). A task blocked by a step has `skipped` `{"reason": "blocked_by_step", "step": "<step id>"}`.
- `steps`, only when a workflow of the targets has a step written as a table, or a step with `needs`: one entry per step of those workflows, in the order of the plan: `workflow`, `id`, `gate`, `state` (`success`, `failure`, `timed_out`, `cancelled`, `skipped`), `flaky` when a task of it passed on a retry, for a skipped step `reason` (`blocked` with `by` and `by_kind` `step` or `task`, `after_failure`, `not_affected`, `when`, `platform`), `tasks` (their ids), and `duration_ms` from the first start of a task of it to the last end, absent for a gate and for a step none of whose tasks started. Each step also has `conclusion` (its state again, under the name GitHub gives it: `success`, `failure`, `timed_out`, `cancelled`, `skipped`) and `title`, the phrase of its line of the report without the mark (`successful in 1.2s`, `failing: build failure`); both are absent from a document written before MIS-0052. `posted` (`true` or `false`) is there only when `--checks github` was given: whether a check run that reports the step was posted (`docs/ci.md`).

- `diagnostics`, only for a task an engine made that said something (MIS-0098): the diagnostics its output was read into, each a `codebase-diagnostic/1` document (`docs/diagnostics.md`). A run with none writes exactly what it wrote before; a cache hit has the same list as the run that stored the task, read from the replayed log.

`duration_ms`, `waited_ms` and the `title` of a step (its phrase holds a duration, rounded to 100 ms) are the only fields that change between two runs of the same plan; everything else is deterministic, and paths are relative to the root of the repository, with `/`.

## Reports

A task may name the JUnit XML reports its test runner writes: `reports = ["junit:<glob>", ...]` (`[tasks.<name>]` or a project's task, wherever `outputs` may be written; resolved and overridden as `outputs` is, `docs/plan.md`). The kind before the first `:` is `junit` only; the glob is relative to the project's directory, with `*`, `?` and `**`. An unknown kind, an empty glob, an absolute one or one holding a `..` segment is a contract error (CBK-0560, exit 2), which `codebase check` and every command that loads the contract report.

After each attempt of the task has ended, and before its retry starts, Codebase finds and reads its reports:

- **Finding.** The walk starts at the literal directory prefix of each glob (its segments before the first one holding a glob character), inside the project's directory, and never leaves it: it follows no symbolic link (a link on the prefix is not entered, and a link the glob matches is recorded, CBK-0562, and not read). The files are taken in name order, and at most 100 per attempt (CBK-0564 for the rest).
- **This attempt's.** A file is read when its modification time is not earlier than the start of the attempt, truncated to the whole second, and its length, modification time and content are not those of a file already read for an earlier attempt of the task in this run. Any other matched file is recorded as `stale` and not read: a report left by an earlier run, or by an earlier attempt that this one did not rewrite. The limit of the rule: a report left by an earlier run within the same second as the start of the attempt is read as this one's.
- **Size.** A file larger than 16 MiB is not read, and at most 64 MiB are read per attempt (CBK-0564).
- **Reading.** A report is read by the crate `codebase-junit` with `roxmltree` (spike S6, `research/junit-xml.md`): bytes in, outcomes out. A document with a DTD is refused, so no entity, internal or external, is ever expanded or resolved, and no file or network is read; a report of more than 1 000 000 XML nodes is refused. A report that is not UTF-8, not well-formed, or whose root is neither `<testsuites>` nor `<testsuite>` is recorded (CBK-0563).
- **Nothing found.** A glob that matches no file in an attempt is recorded (CBK-0561).

Codebase never deletes, moves, creates or writes a file of the repository to do this. Each problem is recorded on the task, as a report with `status` `error`, its `error` and its `code`, the path relative to the root of the repository with `/`, and said once on standard error: `codebase: warning[CBK-05xx]: <task>: report `<path>` of attempt <n>: <why>; see docs/run.md`. **The state of a task and the exit code of the run never depend on its reports**: a task that exits 0 with failed tests is `ok`, and a task that fails with every test passed is `failed`, as without `reports`.

The outcome of a test:

- A test is identified by the `name` of every `<testsuite>` that encloses it (outermost first: bun nests one per `describe`), the `classname` and the `name` of its `<testcase>`; two cases with the same identity in one attempt (its reports put together) are kept apart by their `occurrence` (0, 1, ...).
- `failed`: a `<failure>` or an `<error>`; else `skipped`: a `<skipped>`; else `flaky`: a `<flakyFailure>` or `<flakyError>` (nextest: it failed, then passed on its own rerun); else `passed`. Missing `time`, a lone `<testsuite>` root and unknown elements or attributes are ignored, not errors.
- Across the attempts of the task, a test's outcome is that of the last attempt whose reports hold it, and `flaky` when an earlier result of it failed (or was flaky) and the last one passed.
- The `message` of its first failure-like element is kept, cut to 1024 bytes on a character boundary; the bodies of `<failure>`, `<system-out>` and `<system-err>` are not kept (their size, and the secrets a test may print).

In the JSON, `tests` has `reports` (each file: `path`, `attempt`, `status` `read`, `stale` or `error`, and for an error its `error` and `code`), `cases` (each test: `suites`, `classname`, `name`, `occurrence`, `outcome`, `attempts` with its outcome in each attempt, `message`) and `totals` (`tests`, `passed`, `failed`, `skipped`, `flaky`).

## Annotations

With `--annotate github`, after the summary, on standard output, one GitHub Actions workflow command per flaky task, in the order of the summary, then per flaky test (with `reports`), in the order of each task's cases:

```text
::warning title=flaky::flaky: packages/sdk#test passed on attempt 2 of 3
::warning title=flaky::flaky: nextest / math::fails_once_then_passes in packages/sdk#test failed then passed
```

A test is named by its suites and its name, joined by ` / `. The text is escaped as `codebase check --format github` escapes it (`%`, CR and LF in the message; `%`, CR, LF, `:` and `,` in a property), so that a name cannot end the command or start another. A step shows at most 10 warnings as annotations (`design/08` section 5.1): every line is printed, and when there are more than 10, one last line says how many there are and that the run JSON has them all: `::notice title=flaky::11 flaky tasks and tests: a step shows 10 warnings as annotations; the run JSON (--json) has them all`. Nothing is printed without the option, nor when nothing is flaky. The annotations are not posted through the Checks API.

## The local cache

The task cache is on by default (DEC-0066). `--no-cache` turns it off for the run and `--cache` turns it on even where the machine configuration turns it off (both: exit 2); with neither, `[cache] enabled` of `$CODEBASE_HOME/config.toml` decides, on when it says nothing. `[cache] enabled = false` in the contract of the repository turns it off for every run, `--cache` included (`docs/cache.md`, "Turning it off"). When it is on, the line `codebase: the task cache is on (docs/cache.md; --no-cache turns it off)` is printed once on standard error.

A task whose key is stored is asked for before the scheduler looks at slots: it does not start a process, takes no `--jobs` slot and no slot of a resource class, and ends `ok` with 0 attempts. The summary shows `cached` where it shows the time of a run, and the run JSON has `cache` on every task (`status`, `key`, `reason`; `docs/cache.md`). Its outputs are restored and each of its two logs is replayed byte for byte as the first run printed it, with the task's prefix and the same escaping; the interleaving of standard output and standard error is not kept (all of one stream, then all of the other). A task that is not a hit starts from a clean tree: the paths its `outputs` cover are deleted before it runs (`docs/cache.md`). A task that is not a hit runs, and is stored when it succeeds on its first attempt and nothing of `docs/cache.md` ("What is never cached") applies. `--observe` runs every task for real: the cache is off for it, and the run says so once. `--summarize` (with the cache) adds one line after the summary for each task that missed or was not stored, saying why, and the run JSON has the same text as `cache.miss` (`docs/cache.md`); without the cache it is a usage error. At its end a run with the cache on writes its counters for `codebase cache stats`, saves the digests of the files it read when they changed (the stat cache, `docs/cache.md`), and, when the store is over its limit and nobody else holds it, collects it (`docs/cache.md`); neither counts in the duration of a task.

## Long-running tasks

A task with `persistent = true` is a service (DEC-0080): a dev server, a database, anything that does not end by itself. `codebase run api#dev` starts it, `codebase run web#e2e` starts the services `web#e2e` needs, waits until each is ready, runs the task, and stops them. A service is started like any task (strict environment, the PATH of `codebase exec`, its own process group, its output printed with the prefix `<project>#<task> | `), started once, never retried, and takes the `--jobs` slots of its `resources.cpus` (1 by default) for as long as it runs.

**Readiness.** `ready_when` is a table with `port`, `log`, `http` and `timeout` (`docs/plan.md`). Codebase asks the probes about every 100 ms, from a thread of its own that never makes the scheduler wait; a probe attempt is bounded (a second to connect, a second to answer). When several probes are given, all must hold; one that has held stays held.

- `port`: a TCP connection to the port succeeds on `127.0.0.1` or on `::1`.
- `log`: the text is a literal substring of a whole line the task printed, on standard output or error, tested on the line as the task wrote it (before it is escaped for the terminal, with a CR before the end of the line dropped). A line split across two reads is one line.
- `http`: a `GET` of the `http://` URL, written by hand as HTTP/1.0 over `std::net`, answers with a status below 400. Only the status line is read and no redirect is followed (a 302 is ready). No TLS.
- With no `ready_when`, a service is ready as soon as its process has started, and no task may need it (CBK-0682).

The tasks that need a service start when it is ready. When it is, one line goes to standard error: `codebase: <id>: ready (<what held>) after <duration>`, for example `codebase: packages/api#dev: ready (port 3000, log "listening") after 1.2s`; the run JSON records the time as `ready_ms`. A service that is not ready within `ready_when.timeout` is stopped with the usual termination request and kill, ends `timed out` (`codebase: <id>: not ready after <timeout>`, CBK-0685), and the tasks that need it are skipped.

**Lifetime.** A service that a target of the run selects directly (`codebase run api#dev`, `codebase run '*#dev'`, a workflow step that targets it) is held: the run lasts until Ctrl-C or a failure, even when nothing needs it. A service that is only reached through `needs` is stopped when every task that needs it has ended or been skipped: one line says `codebase: <id>: stopped (nothing needs it any more)`, its state is `stopped` and it counts as passed (in `totals.ok`; the totals have no count of their own). Several services run together and print with their prefixes. A held service and an independent task that is exclusive (`interactive`, MIS-0123) wait for each other until Ctrl-C by design.

A service that ends by itself, with any exit code, has failed (CBK-0686), and a failure stops the other services as it stops the other tasks (`--continue` lets them run on). Ctrl-C, SIGTERM and SIGHUP ask every service to stop (`SIGINT` to its group), then kill it after `--kill-grace`; the run exits 130 even when it was only services, and no process is left, children of the service included. A run is ended too when every task has ended: a held service never ends by itself, so a run with a held service ends by Ctrl-C or a failure. A service that cannot be started (a program not on the PATH, CBK-0533) fails as any task does.

**Cache.** A persistent task is never cached, and neither is a task that needs one (its result depends on a running service that its key does not see): both are `uncacheable`, neither reads nor writes the store, and the other tasks of the run are cached as usual (`docs/cache.md`). `--observe` runs the services for real.

**Slots.** A task that needs services must be able to get its own slots beside theirs: if the slots of the services it needs plus its own are more than `--jobs`, the plan is refused before anything starts (CBK-0687).

An example `codebase.toml`:

```toml
schema = 1

[tasks.dev]
for = "packages/api"
persistent = true
script = "exec node server.js"
ready_when = { port = 3000, log = "listening", timeout = "30s" }

[tasks.e2e]
for = "packages/web"
run = "playwright test"
needs = ["packages/api#dev"]
```

`codebase run packages/api#dev` runs the server until Ctrl-C; `codebase run e2e` starts it, waits for port 3000 to accept connections and for the line `listening`, runs the tests, stops the server and exits with the status of the tests.

### Interactive tasks

A task with `interactive = true` owns the terminal (DEC-0080 section 6): a REPL, a prompt, `npm init`, a dev server with keyboard shortcuts, a test runner in watch mode. Its standard input, output and error are those of `codebase run`, as they are: nothing is prefixed, escaped or captured, no thread reads its output, and it stays in the foreground process group of the terminal (it is not given a group of its own, and Codebase never signals its own group). It is never cached and it runs alone: it starts only when no other task runs, nothing starts while it runs, and the tasks that need it start after it has ended. This is the `exclusive` flag of the scheduler, which the contract field sets.

- **One per run.** At most one interactive task is selected. Two or more is a plan error found with the others, before any task starts, exit 1 (CBK-0690). An interactive task may not need a persistent task (CBK-0684 of the plan: the service would write to the same terminal).
- **What Codebase prints.** Everything the other tasks printed is written first, the live block of steps (on a terminal) is taken off the screen for good, then one line, `codebase: <id>: interactive, the terminal is yours`, and the task starts. While it runs, Codebase writes nothing on its streams: what it would say (a Ctrl-C notice, a timeout) is kept and written when the task has ended, before the summary.
- **Ctrl-C.** The terminal sends it to the foreground group, so the task gets the signal itself and Codebase gets it too. Codebase does not signal the task a second time: it waits, for as long as the task needs to clean up, and the run ends with exit 130 once the task has ended (its state is `interrupted`). A second Ctrl-C kills the task, by its process id (`SIGKILL`). An interrupt that did not come from the terminal (a `kill` of Codebase alone, `SIGTERM` or `SIGHUP`) is passed on as `SIGTERM` to the task's process id after `--kill-grace`. A `timeout` or a failure that stops the run sends `SIGTERM` to the task's process id at once, then `SIGKILL` after `--kill-grace`, as for any task. Only the task's own process is signalled: a child of the task that left its process is not found by Codebase (the group is the terminal's), so the task should end its children itself. On Windows the console sends the Ctrl-C to every process attached to it, and a stop that is not a Ctrl-C ends the process tree with `taskkill`.
- **Persistent and interactive.** A task that is both (a dev server with keyboard shortcuts) is run as the one task it is: it lasts until it ends or Ctrl-C, whatever its `ready_when` (nothing runs beside it to wait for it). When it ends with status 0 (the user quit it), the task passes and the run ends; it is not a service that ended by itself (CBK-0686).
- **`--json`, `--report-md`, `--annotate`, `--checks`** work as for any task; the run JSON holds no log of any task, so there is none of this one. With `--observe` the task is observed when it ends, as the others.
- **Cache.** `uncacheable`, reason `an interactive task is never cached` (`docs/cache.md`): it always runs, and a task that needs it, or that it needs, is cached as before.
- **Not done.** A pseudo-terminal of Codebase's own, tasks that read the terminal in parallel, watch mode. The tests have no terminal (they check, on pipes, the bytes, the standard input, exclusivity, the signals and that no process is left); a real pseudo-terminal check was done by hand with `script -qec "codebase run repl --no-cache" /dev/null` on Linux: the task saw a terminal on its standard input and output, its process group was the foreground group of the terminal (`ps -o pgid,tpgid`), and a typed Ctrl-C ended the run with 130.

## What is carried and not enforced yet

| Field | In this version |
| --- | --- |
| `persistent = true` | acted on: the task is a service ("Long-running tasks", below); checked by the plan (`docs/plan.md`, CBK-0680 to CBK-0684) |
| `cache`, `inputs`, `outputs` | read by the local cache, which is on by default (`docs/cache.md`): `cache = false` keeps a task out of it; with the cache off they change nothing |
| `protected` | not enforced yet: nothing is restored before a task |
| `network` | not enforced yet: there is no sandbox |
| `resources.memory` | not enforced yet: `resources.cpus` and `resources.class` count (`docs/resources.md`), declared memory does not |
| `ready_when` | acted on: the probes that say when a service is ready ("Long-running tasks", below) |
| `interactive` | acted on: the task has the terminal and runs alone ("Interactive tasks", above); checked by the plan (`docs/plan.md`, CBK-0684) |
| `reports` | read after each attempt into the run JSON ("Reports", above); the state of a task and the exit code never depend on them |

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

The built-in steps of a workflow come first, then the tasks. The state (`ok`, `flaky`, `failed`, `timed out`, `skipped`, `interrupted`, `stopped`), the id, the attempts and how the last failed one ended, or why the task did not start, then the duration from the start of the first attempt to the end of the last, rounded to 100 ms. The duration ends each line and is the only field that changes from run to run, but for the wait of a task that waited for a slot of its class: `1 attempt, waited 4.1s for slot heavy`, and `not started: interrupted while waiting for slot heavy` for one skipped while it waited (`docs/resources.md`). An interrupted run ends with `interrupted: Ctrl-C stopped the run`.

## Exit codes

| Exit | Meaning |
| --- | --- |
| 0 | every task succeeded (a flaky one included) |
| 1 | a task failed, timed out or was skipped, the plan has an error, or a manifest of `tools/` is invalid |
| 2 | `codebase.toml` or `codebase.lock` is invalid (a problem of a workflow, CBK-0539, included, also one that only the merge of the layers of `extends` shows), the contract asks for what this version refuses (CBK-0527 to CBK-0532, CBK-0535), a class name that is not valid (CBK-0536), `$CODEBASE_HOME/config.toml` is invalid (CBK-0537), `--base` names no commit (CBK-0702), or a usage error |
| 4 | the environment: a tool not installed or not the lock's, a command not on the PATH of its task, no home of the store, the clock, the Ctrl-C handler cannot be installed; with `--affected`, a shallow clone without the base or its merge base (CBK-0701), unrelated histories (CBK-0703), a change `git` cannot read (CBK-0704) |
| 130 | interrupted by Ctrl-C, or (Unix) by `SIGTERM` or `SIGHUP` |

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are `CBK-0527` to `CBK-0535` (one number of that range, once used for a task `run` could not start, was retired in MIS-0122 and is not reused), `CBK-0685` to `CBK-0687` for services, in `codebase_run::codes`, and `CBK-0690` for interactive tasks, in the `codebase` crate (`run/prepare.rs`).

- CBK-0527: `mode = "loose"` in `[env]` or in a task's `env`: `codebase run` runs tasks with a strict environment only, since the waiver that must justify a loose one is not enforced yet. List the variables in `pass`.
- CBK-0529: the `run` or the `script` of a task holds a `{{ ... }}` template, which is not evaluated. Write the value in the command.
- CBK-0530: a `run` that the shell-less parser refuses: shell syntax (a pipe, a redirection, `$`, a glob...), a quote left open, an empty command. Use `script` for a shell script.
- CBK-0531: an environment file of `env.files` does not exist, cannot be read, is not valid UTF-8, or is not a relative path inside the repository. Create the file, or remove it from `files`.
- CBK-0532: a line of an environment file is not `KEY=VALUE`, or holds a NUL character; the message has its number. Write it as `KEY=VALUE`, or start it with `#`.
- CBK-0533: the program of a task is not on the task's PATH; the message names that PATH. Add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine.
- CBK-0534: the program of a task was found and could not be started (not a program of this system, no permission). The task has failed.
- CBK-0535: the `run` or the `script` of a task holds a NUL character, which no command line can hold; nothing is started. Remove it.

The long-running tasks (MIS-0122, DEC-0080) have the codes `CBK-0685` to `CBK-0687`; `CBK-0688` and `CBK-0689` are kept for this range.

- CBK-0685: a service was not ready within `ready_when.timeout` (`60s` when it says none). The line `codebase: <id>: not ready after <timeout>` says so, the service is stopped and has timed out, and the tasks that need it are skipped. Check what the service printed, that it listens where `ready_when` says (`port`, `http`) or prints the text of `log`, or give `timeout` more time.
- CBK-0686: a service ended by itself while the run went on. A persistent task runs until the run stops it, so one that ends has failed, whatever its exit code, and it fails the run (and stops the other services unless `--continue`). Read what it printed; if the task is meant to end, remove `persistent = true`.
- CBK-0687: a task needs services and could never get a slot: the slots of the services it needs (`resources.cpus`, 1 each) plus its own are more than `--jobs`, and the services keep their slots until the task has ended. A plan error found before anything starts, exit 1. Raise `--jobs`, or lower the `resources.cpus` of the tasks.

The interactive tasks (MIS-0123, DEC-0080) have the code `CBK-0690`; `CBK-0691` to `CBK-0694` are kept for this range.

- CBK-0690: more than one interactive task is selected. An interactive task owns the terminal's standard input, output and error, so two could not share it; the message names them all. A plan error found before any task starts, exit 1. Name one of them as the target, or remove `interactive = true` from the others.

The reports and the run's JSON (MIS-0041) have the codes `CBK-0560` to `CBK-0565`: CBK-0560 is a code of the contract (`codebase_contract::codes::REPORTS`), the others are in `codebase_run::codes` and are warnings that change neither the state of a task nor the exit code.

- CBK-0560: an entry of a task's `reports` is not `junit:<glob>`, or its glob is empty, absolute or holds a `..` segment; an error of the contract, exit 2. Write `junit:` and a glob relative to the project's directory, such as `junit:reports/*.xml`.
- CBK-0561: a glob of `reports` matched no file after an attempt. Check that the test runner writes its JUnit report there, with that name.
- CBK-0562: a report cannot be read, or the glob matches a symbolic link, or a directory of its literal prefix is one: a link is not followed. Have the runner write the report itself inside the project's directory.
- CBK-0563: a report is not a JUnit XML document Codebase reads: not UTF-8, not well-formed, a DTD, more than 1 000 000 nodes, or a root other than `<testsuites>` or `<testsuite>`. Check the runner's JUnit options.
- CBK-0564: a limit of the reports is reached: more than 100 files in one attempt, a file over 16 MiB, or 64 MiB read in one attempt; what is past the limit is not read. Narrow the glob, or split the reports.
- CBK-0565: the run's JSON cannot be written to the file of `--json` (a directory that does not exist, no permission); the run's summary and exit code are unchanged. Give a path that can be written.

- CBK-0552: the Markdown of `--report-md` cannot be appended to its file (a directory, no permission, a path that does not exist); the run's summary, final block and exit code are unchanged. Give a path that can be written. The other codes of the reporting of a workflow, CBK-0548 to CBK-0551, are those of `--checks github` (`docs/ci.md`).

## Limits

- The cache is on by default and keeps successes only (`docs/cache.md`); no sandbox, no memory accounting; services and interactive tasks are run as "Long-running tasks" says (no `restart_on_change`, no watch mode, no probe by command or file, no TLS). Resource classes and their limits: `docs/resources.md`.
- A process that outlives Codebase when Codebase is killed is not stopped (no `PR_SET_PDEATHSIG`, no job object: they need `unsafe`).
- Reports: JUnit XML only; a report left by an earlier run within the same second as the start of an attempt is read as that attempt's; no quarantine of flaky tests and no history of them across runs.
- Live mode is for Unix terminals; a Windows run prints the transition lines. A workflow of strings only has no steps in the plan: it has no live block, no final block and no `steps` in the run JSON, and is reported as checks by `--report-md` and `--checks github` only.
- Workflows: no nesting of workflows and no conditions on the outcome of a step (DEC-0057 11); `codebase:check` runs with Codebase's own environment, not the strict one (above).
- Windows: no grace before a kill, a Ctrl-C reaches the tasks through the console rather than from Codebase, and children left by a task that exited are not ended. The Windows and macOS behaviours are checked by CI only.
