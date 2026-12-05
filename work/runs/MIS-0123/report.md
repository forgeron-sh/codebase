# MIS-0123 report (coder)

## What was built

`codebase run` gives the terminal to a task with `interactive = true`.

- `prepare.rs`: more than one interactive task in the selected plan is `CBK-0690`, a plan error with what, why and fix, exit 1, found before any task starts (before the environment files, the PATH and the processes). `Prepared.interactive` carries the flag; an interactive task gets no `service` (see below).
- `mod.rs`: the scheduler task of an interactive task is `exclusive` (the flag of MIS-0121).
- `process.rs`: the task's standard input, output and error are inherited, no reader thread, no `process_group(0)`. Before its first process, `give_terminal` takes the live block off the screen, queues the line `codebase: <id>: interactive, the terminal is yours` and waits until the writer has flushed everything queued before it. While the task runs, Codebase's own lines (`say`) are kept and written when its last process has ended. Stops go to the task's pid only (`kill_process`), never to a group: a timeout or a failure sends `SIGTERM` at once and the scheduler's kill sends `SIGKILL` after the grace; a Ctrl-C sends nothing (the terminal reached the task already) until `--kill-grace` has passed, then `SIGTERM`; a second Ctrl-C kills at once. The "kill what is left of the group when the process exits" step is skipped for it.
- `cache.rs`: `uncacheable`, reason `an interactive task is never cached`; tasks that need it or that it needs are cached as before.
- Docs: `docs/run.md` ("Interactive tasks", the CBK-0690 entry, the table of fields, the limits line), `docs/plan.md`, `docs/cache.md`.

## Milestones and checks

| Id | Check | Result |
| --- | --- | --- |
| I1 | `cargo test -p codebase --test run_interactive`: `two_interactive_tasks_selected_are_a_plan_error_and_nothing_starts` (CBK-0690, exit 1, no ordinary task started either; one interactive task selected by id is fine), `an_interactive_task_is_never_cached_and_one_that_needs_it_is` (JSON: `uncacheable` with reason `interactive`; the task it needs and the one that needs it miss then hit) | pass |
| I2 | same file: `the_output_is_not_prefixed_and_the_task_reads_the_runs_standard_input` (bytes incl. an ESC sequence and a last line without an end of line reach stdout unchanged, the task reads the run's stdin, stderr unprefixed, the line once), `nothing_runs_beside_it_and_the_tasks_that_need_it_start_after_it` (fixture marks `enter`/`leave` adjacent in the log, no overlap file, `pre` before, `post` after) | pass |
| I3 | same file: `ctrl_c_ends_an_interactive_task_that_does_not_catch_it`, `..._that_catches_it_and_it_gets_the_signal_once` (exactly one `int` in the task's log, no `term`), `a_second_ctrl_c_kills_..._that_ignores_both_signals`, `a_timeout_asks_..._by_its_pid_then_kills_it_after_the_grace`, `a_sigterm_to_the_run_alone_reaches_the_task_after_the_grace`, `an_interactive_and_persistent_task_ends_the_run_when_it_ends`, `..._runs_until_ctrl_c`; the run is the leader of its own group and the test sends `SIGINT` to that group; exit 130, no process left (pid files) | pass |
| I4 | `the_docs_describe_the_code_and_say_interactive_is_acted_on`; `plan_cli` (code lines of the plan unchanged); `codebase check --strict` exit 0; `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings` clean | pass |

Also run and green: `run_services`, `run_signals`, `run_order`, `run_output`, `run_steps`, `run_cli`, `cache_run`, `run_json`, `plan_cli`, `codebase-run` tests. `cargo nextest` is not installed: `cargo test` was used. Windows was not built here (the code is `cfg`-guarded; clippy is clean on Linux only).

## Manual check on a pseudo-terminal (Linux, 2026-12-05)

`printf 'Ada\n' | script -qec "codebase run repl --no-cache" /dev/null` with a task that prompts, reads, tests `[ -t 0 ] && [ -t 1 ]` and prints `ps -o pid,pgid,tpgid`: the line `codebase: packages/a#repl: interactive, the terminal is yours`, then `name? Ada`, `hello Ada`, `tty-yes`, and the task's pgid equal to its tpgid and to Codebase's own group (it is in the terminal's foreground group); exit 0. With a task that traps INT (`echo got-int; exit 5`) and a typed `^C` (`\003` through `script`): the task printed `got-int` once, Codebase then printed its interrupted lines, the run exited 130. No `tcsetpgrp` and no new dependency were needed: the Stop-when conditions are not met.

## Decisions where the contract left room

- **No second signal after a Ctrl-C** (see NB-0131 N6). The contract says the termination request after a Ctrl-C goes to the child's pid; sending it at once made the first manual pty run kill a task that was cleaning up after the terminal's SIGINT. The request now follows after `--kill-grace`. This is also how the "signal it twice" Stop-when case is avoided: the task gets one SIGINT, from the terminal.
- **Interactive and persistent** is one ordinary exclusive task (NB-0131 N5). `codebase-run` would count a clean exit of a service as a failure, and a service cannot be waited for while nothing runs beside it.
- **Lines kept while it runs**: Codebase's own lines (a Ctrl-C notice, a timeout line, step lines of the plain tracker) are written when the task has ended, before the summary, not dropped.
- **Code placement**: CBK-0690 is a constant in `prepare.rs` (NB-0131 N2); `codebase-run` is outside `touches`.
- **Run JSON**: nothing added (NB-0131 N1).
- **Test fixed after its commit**: `a_task_that_ignores_both_signals_is_killed_by_its_pid_after_the_grace` assumed a kill after the grace for a Ctrl-C; the scheduler, as for any task, waits after the first Ctrl-C and kills on the second. It became `a_second_ctrl_c_kills_...` plus `a_timeout_asks_...` (the grace applies to a timeout). The docs test was relaxed to not forbid the words `CBK-0691`..`0694` ("kept for this range"), only a described entry. `catches_it` was strengthened to require no signal but the terminal's. Early runs of the tests used a target directory other than the mission's by mistake; everything was rerun with `CARGO_TARGET_DIR=/home/claude/target-0123`.

## Not done

A pseudo-terminal of Codebase's own, tasks that read the terminal in parallel, watch mode, Windows beyond compiling by design (not built here). Leftovers in `work/notebook/NB-0131-mis-0123-leftovers.md`.
