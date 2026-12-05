# MIS-0030 fix round 1 (coder)

From the review (`work/runs/MIS-0030/review.md`, verdict valid, no blocking finding) and the owner's decision of 2026-11-30, relayed by the orchestrator: Windows is not a priority but must not regress, and the most conservative choice is taken.

## What changed

- **The list is the five names the delegate rules had before the mission.** `WINDOWS_SYSTEM_VARIABLES` is now `SystemRoot`, `WINDIR`, `PATHEXT`, `TEMP`, `TMP`, so the delegate rules lose nothing. Since the list is shared, `exec --strict` and the tasks of `codebase run` keep the same five on Windows. Unix is unchanged.
- **N3.** Each entry of the constant has its own one-line comment.
- **N1.** The claim that the delegate rules read the same constant can now fail a test:
  - `the_environment_is_strict` imports `WINDOWS_SYSTEM_VARIABLES` and filters exactly its names, on Windows only, instead of a copied list.
  - `the_windows_names_reach_a_task_on_windows_only_with_their_values` replaces the presence-only test. It first checks that the constant holds the five names `docs/exec.md` lists. Then a delegate task runs `fake-delegate show <the five> CANARY_OF_THE_TEST`. On Windows, each name must reach it with Codebase's value and the canary must not. On Unix, nothing must reach it, since the delegate rules keep no `TEMP` there.
  - `fake-delegate` gained a `show` command that prints `NAME=value`.
- **N2.** In `docs/exec.md`, the left-out `ComSpec` now cites its evidence: `cmd` defines it for the scripts it runs, as observed on the Windows CI runner since MIS-0026, and `WINDOWS_SHELL_OWN` in `crates/codebase/tests/run_env.rs` allows for it. The `PATHEXT` sentence is gone, because `PATHEXT` is now kept.
- **Docs.** `docs/exec.md` and `docs/run.md` give `WINDIR` and `PATHEXT` a row: "kept so that the delegate rules keep what they passed before MIS-0030 (owner decision, 2026-11-30); not shown to be needed by Node or npm (diagnostic job 142008774371)". `SystemRoot` keeps its CI evidence, and `TEMP` and `TMP` keep their Microsoft source.
- **Tests set to five names.** The exec, `run_env` and unit tests now expect five names. On Windows, `WINDIR` and `PATHEXT` must reach the child with their values; on Unix, the decoy `WINDIR` and `PATHEXT` must stay absent. The unit test `on_windows_names_have_no_case_and_system32_comes_from_systemroot` expects `windir` back in the strict child on Windows.

## Checks first

The tests commit f8addca fails on the code before the fix (e429d38's three-name list), on Linux:

- `exec::tests::strict_keeps_the_windows_names_on_windows_only_and_nothing_else` fails;
- `exec::tests::on_windows_names_have_no_case_and_system32_comes_from_systemroot` fails;
- `codebase-rules` `the_windows_names_reach_a_task_on_windows_only_with_their_values` fails with "the shared list is not the one of docs/exec.md": left `["SystemRoot", "TEMP", "TMP"]`, right the five.

The fix 909bc5c makes them pass.

## Commits

- f8addca test(exec): the shared Windows list is the five names of the delegate rules, checked with values
- 909bc5c fix(exec): the shared Windows list keeps the five names the delegate rules passed before
- the docs commit, then this file and the mission Log

## Results

- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked` on Linux: 1101 passed, 9 skipped.
- CI at the new head: recorded in the PR and in the final message to the orchestrator.

Not done, as asked: nothing beyond N1, N2, N3 and the owner's decision. N4 is answered by the decision. N5 (npm's cache under `--strict`) stays a finding.
