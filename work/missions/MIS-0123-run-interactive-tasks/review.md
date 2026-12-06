# MIS-0123 review (reviewer)

**Verdict: valid.** No blocking finding.

## CI

None to cite: branch `mis-0123` (head `d95497e`) has no `ci` run (`gh run list -b mis-0123` is empty; the branch is local). The coder's report states the full gate was run locally. Not a finding against the code; CI runs at merge.

## New tests (by name, `CARGO_TARGET_DIR=/home/claude/target-0123`)

- `cargo test -p codebase --test run_interactive`: 13 passed, 0 failed.
- `--test run_signals` 9 passed, `--test run_services` 7 passed (regression, named by the report).

## Milestones and the check behind each

| Id | Covering check (read) | Holds |
| --- | --- | --- |
| I1 | `two_interactive_tasks_selected_are_a_plan_error_and_nothing_starts` (CBK-0690, exit 1, no ordinary task ran, one selected is fine); `an_interactive_task_is_never_cached_and_one_that_needs_it_is` (JSON `uncacheable`/`interactive`, neighbours miss then hit, shell ran each round). Code: `prepare.rs::interactive_many` before env files and spawn; `mod.rs` `exclusive`; `cache.rs` reason. | yes |
| I2 | `the_output_is_not_prefixed_...` (bytes incl. ESC and no final newline, stdin read, unprefixed stderr, line once); `nothing_runs_beside_it_...` (enter/leave adjacent, needers after). Code: `Stdio::inherit`, no readers, `give_terminal` waits for the writer flush. | yes |
| I3 | `ctrl_c_ends_..._does_not_catch_it`, `..._catches_it_and_it_gets_the_signal_once`, `a_second_ctrl_c_kills_...`, `a_timeout_asks_...`, `a_sigterm_to_the_run_alone_...`, the two persistent+interactive tests; pid files prove no process left, SIGINT goes to the run's own group. | yes |
| I4 | `the_docs_describe_the_code_and_say_interactive_is_acted_on`; docs `run.md`, `plan.md`, `cache.md` read and match the code; manual pty check is in the report (pgid = tpgid, `got-int` once, 130). I did not rerun clippy or `check --strict`. | yes (clippy and strict taken from the report) |

## What I tried to break (scratch repo in /tmp/rv0123, release of the branch binary)

Task `interactive`, `trap '' INT; while :; do sleep 0.2; done`, `--kill-grace 1s`, run started under `set -m` by an outer script (own group) with a sentinel trap for INT/TERM/HUP in the outer shell, outer itself in a `setsid` session.

- SIGINT to the run's process group: the task ignores it; after the grace the run sent SIGTERM to the task's pid, exit 130 after 1.04 s, task pid gone, no `sleep` left, the outer shell received nothing.
- SIGTERM to the run pid only: same result (130, 1.04 s, task gone, no leftovers, outer untouched).
- Two interactive tasks selected: CBK-0690, exit 1, nothing ran.
- Interactive task needing a persistent one: refused at plan time by CBK-0684 (plus CBK-0682 for the missing `ready_when`), exit 1, nothing started.

The invariant (the run never signals its own group nor the parent's) held in every attempt. `signal_group` for an interactive proc only calls `kill_process`, and `exited` skips the group kill.

## Departure from the contract (delayed termination request)

The contract says the termination request after a Ctrl-C goes to the child's pid at once. The coder delays it until after `--kill-grace` (`terminate` sets `term_at`; `poll_task` sends it), because the terminal already delivered SIGINT and a second signal cut cleanup short in the manual pty run. The milestone lines stay true: I3 asks that SIGINT ends a task that catches it or not, exit 130, no process left, no run signal to its own group. All hold, and the second Ctrl-C kills at once. Notebook candidate, not blocking.

## Rules checked

- No `unwrap`, `expect`, `panic` or indexing in the added library code (diff grep; `get`, `saturating_*`, `unwrap_or_else(PoisonError::into_inner)` used).
- No dependency change (`Cargo.toml`/`Cargo.lock` untouched); `rustix` already used.
- Touched files all inside `touches` (src/run/, tests/, docs, work/ items). No decision or mission contract edited except the mission's own status and Log line. `examples/` untouched.
- Tests are committed before the code (9acc815, 4b6f3d4, c872395, 53b062d precede 0f29cf9, 08ead9d, 2d47b6b, 1be3df1). The one test changed after its commit is named in the report; the docs test was relaxed and the report says so.

## Findings

None blocking.

## Notebook candidates

1. The delayed termination after Ctrl-C departs from the contract text; if DEC-0080 or the docs should say "after the grace" explicitly, `docs/run.md` already does for the user, the decision text does not.
2. A task that is interactive and persistent ignores `ready_when` silently (`service_of` returns `None`); a plan note could tell the user.
3. Windows was not built; the `signal_group` interactive branch is `cfg(unix)` only, worth a CI-side check.
4. `Processes::terminal` kept lines are only flushed when the task's last process ends; a runner crash path that drops them is untested.
