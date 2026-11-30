# MIS-0030 report (coder)

Branch `claude/mis-0030-strict-windows`, from the contract commit 379fdd9. Pull request #52 (draft).

## What I built

On Windows, `codebase exec --strict`, the tasks of `codebase run` and the delegate rules now keep one list of the variables Windows needs to start a program: `codebase_rules::delegate::WINDOWS_SYSTEM_VARIABLES` = `SystemRoot`, `TEMP`, `TMP`, each with a one-line comment saying what fails without it. It lives in `codebase-rules`, which `codebase` already depends on: no new dependency between crates. The delegate rules use it in place of their private `SYSTEM_VARIABLES`; `exec::is_kept` adds it to `KEPT` when the system is `System::Windows`, compared without case like the rest of the allowlist. `codebase run` builds a task's environment with `exec::child_environment`, so it gets the list with no change of its own (`crates/codebase-run/` is untouched). On Unix the strict environment is what it was: `is_kept` only looks at the list for `System::Windows`.

The test `node_real` has its full check back on every system: its `cfg!(windows)` branch that asserted the abort is gone; `exec --strict -- node -e` prints the store's `process.execPath` and a `crypto.randomUUID()`, `exec --strict -- npm --version` and `npx --version` print npm 11.19.1, and a task of `codebase run` (`node -e "process.stdout.write(require('crypto').randomUUID())"`, in a one-project workspace) prints a UUID.

## How the list was found (W2)

A temporary diagnostic in `node_real.rs` (commits 7fada41 and 25d6b13, removed in bb97e15) ran the store's `node.exe`, `npm.cmd` and `npx.cmd` directly on the Windows runner, with `env_clear`, the allowlist of `--strict` and `PATH` = node's directory and `System32`, plus chosen names. Job 142008774371 (windows-2025, Node 24.22.3):

- allowlist only, or with `WINDIR` alone: `node -e "...randomUUID()"`, `npm --version`, `npx --version` and `npm config get cache` all exit 134 (the CSPRNG assertion);
- with `SystemRoot` alone: all four exit 0;
- the five names of `delegate.rs` minus `SystemRoot`: exit 134; minus `WINDIR`, `PATHEXT`, `TEMP` or `TMP`: exit 0;
- the five plus `ComSpec`, `APPDATA`, `LOCALAPPDATA`, `PROCESSOR_ARCHITECTURE`, `NUMBER_OF_PROCESSORS`: exit 0, the only difference being npm's cache directory (`%LOCALAPPDATA%\npm-cache` instead of `%USERPROFILE%\npm-cache`).

The final list and the evidence for each name:

| Name | Evidence |
| --- | --- |
| `SystemRoot` | failing CI check without it: job 142008774371 (exit 134 without it, 0 with it alone); before this mission, job 141975092853 (`exec --strict -- node`, exit 134) |
| `TEMP` | already in the allowlist of every system; Microsoft, GetTempPath2W and GetTempPathW (URLs in `docs/exec.md`): the temporary directory is the first set of `TMP`, `TEMP`, `USERPROFILE`, the Windows directory. Needed in the shared list for the delegate rules, whose own allow-list does not hold `KEPT` |
| `TMP` | the same Microsoft source: GetTempPath reads `TMP` first, so keeping it keeps the directory the user chose |

`WINDIR` and `PATHEXT`, two of the five starting names, are left out: nothing failed without them (job 142008774371 for Node and npm; job 142012716393, the whole workspace on Windows including the delegate tests, green with the three names), and I found no primary source saying a program needs them (`cmd` sets `PATHEXT` and `ComSpec` itself; Codebase finds commands with the `PATHEXT` of its own environment). That narrows the delegate rules on Windows by these two names; I read W2 ("the smallest list that works"; "a name that is not needed is not added") as asking for it. If the owner prefers the delegate rules unchanged, putting the two back is one line each, with the reason "kept from the delegate rules' earlier list".

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 one list, used by exec, run and the delegate rules | `exec::tests::strict_keeps_the_windows_names_on_windows_only_and_nothing_else` and `on_windows_names_have_no_case_and_system32_comes_from_systemroot` (pure functions, run on every system); `tests/exec.rs` `strict_keeps_the_windows_names_with_their_values_on_windows_only` (Windows: each name reaches the child with Codebase's value, a canary does not; Unix: decoys `SystemRoot`, `WINDIR`, `PATHEXT`, `TMP` set in Codebase's environment do not reach the child) and `strict_reduces_path_and_the_environment_to_the_allowlist` (exact set, now with the Windows names on Windows and a canary); `tests/run_env.rs` `a_task_sees_exactly_its_allowlist_names_and_files` (the same for a task, values checked on Windows, decoys absent on Unix); `codebase-rules` `tests/delegate.rs` `the_windows_names_reach_a_task_on_windows_only` | the two unit tests fail before the fix on Linux (run at 9f447c0); all green on the three systems in CI (check jobs 142012716393 Windows, 142012717155 Linux, 142012717467 macOS) |
| J2 Node, npm and a `codebase run` task start under the strict environment on Windows | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real` | green in `tools-real`: Windows 142012717395 (ran in 50 s, not skipped), Linux 142012717720, macOS 142012717866; locally on Linux in 38 s. Fails before on Windows: job 141975092853 and the diagnostic job 142008774371 |
| J3 the list is documented and minimal | `docs/exec.md` (a table with the reason and evidence of each name, the names examined and left out, Unix unchanged), `docs/run.md` (its own table, Unix unchanged); fmt, clippy, nextest, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check` | all clean locally; CI check jobs green |

`tools-real` triggered on the pull request because `crates/codebase/tests/node_real.rs` is in its paths; the workflow was not edited. No help text changed, so `docs/cli.md` is unchanged.

## Results

- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked` (Linux): 1101 passed, 9 skipped. Windows CI: 1059 passed, 8 skipped.
- `cargo deny check`: advisories, bans, licenses, sources ok. `cargo xtask lint-selftest` passed. `cargo xtask shop --check` exits 0.

## Decisions where the mission left room

- The constant is in `codebase-rules` (`delegate` module, public), the crate both users already reach.
- The three names, not the five (above).
- The fixture tool of `exec` prints the values of the names listed in `CODEBASE_EXEC_FIXTURE_SHOW`, so that the exec test checks values, not only names.
- On Unix the leak checks set the Windows names as decoy strings in Codebase's environment (never a path); on Windows the tests use the runner's own values, since a wrong `SystemRoot` would stop the child from starting.

## Tests changed after their commit, and history

- The tests commit 9f447c0 was amended before any push, to the three-name list, once the diagnostic was read; no test was changed after it was pushed.
- The existing unit test `on_windows_names_have_no_case_and_system32_comes_from_systemroot` now expects `SystemRoot` in the strict child on Windows: the behaviour it checks is the one this mission changes.
- The diagnostic commits (7fada41, and its format fix 25d6b13) stay in the history; bb97e15 removes the diagnostic. 7fada41 failed the `check` jobs at `cargo fmt --check`.

## What I could not do

- The new integration tests were not run on Windows against the code before the fix: the only Windows machine is the CI runner and I push to this branch only. The "before" evidence on Windows is the diagnostic job and MIS-0029's job 141975092853; the unit tests show the failure before on Linux.

## Findings (not blocking)

- Under `--strict` on Windows, npm keeps its cache in `%USERPROFILE%\npm-cache` rather than `%LOCALAPPDATA%\npm-cache` (no `LOCALAPPDATA`): it works, in another place than the user's npm outside Codebase.
- The existing delegate test `the_environment_is_strict` still filters the five old names out of the child's list; it passes, but could now filter only the three.
