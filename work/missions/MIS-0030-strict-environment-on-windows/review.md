# MIS-0030 review (reviewer, light lane)

Branch `claude/mis-0030-strict-windows` at 1de59eb (PR #52), reviewed 2026-11-30.

## Verdict: valid

No blocking finding. Every milestone line has a check that was seen to pass, on Windows in CI. The J1 unit tests fail on the code before the fix, which I reproduced. J2 failed on Windows before (job 141975092853, exit 134), and the diagnostic job shows why. On Unix, the strict environment is byte for byte unchanged through both `exec --strict` and a `codebase run` task, with decoy Windows names set.

The delegate rules now keep 3 Windows names instead of 5: `WINDIR` and `PATHEXT` are gone. That is a behaviour change of `codebase check --delegates` on Windows. The contract allows it (W2, J3 "minimal"), and the evidence supports it. The owner should still acknowledge it, because the Objective names only the Unix side as unchanged (section "Point 1" below).

## Command results

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` (Linux x64) | 1101 run, 1101 passed, 9 skipped |
| `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real --locked` | 1 run, 1 passed (38.7 s, real nodejs.org) |
| `cargo deny check` | advisories, bans, licenses, sources ok |
| `cargo xtask lint-selftest` / `cargo xtask shop --check` | passed / exit 0 |
| The new and touched env tests at 9f447c0 (tests only, the code before the fix), in a scratch copy | 7 run: the 2 `exec::tests` unit tests FAIL (`strict_keeps_the_windows_names_on_windows_only_and_nothing_else`, `on_windows_names_have_no_case_and_system32_comes_from_systemroot`); the 5 integration tests pass, as expected on Linux |
| CI at head 1de59eb | `check` success on Windows (142020007829: 1059 passed, 8 skipped), Linux and macOS; `node` (tools-real) success on Windows (142020008494: `node_real` PASS in 19.2 s, not skipped), Linux and macOS |

The cited jobs, read with `gh api .../jobs/<id>/logs`:

| Job | Commit | What the log says | Matches the report |
| --- | --- | --- | --- |
| 141975092853 | 4d05f7d | `exec --strict node` fails: "Assertion failed: ncrypto::CSPRNG(nullptr, 0)", `left: 134` | yes |
| 142008774371 (diagnostic) | 7fada41 | `base` and `WINDIR` alone: node, npm, npx and `npm config get cache` exit 134. `SystemRoot` alone: all 0. The five names minus `SystemRoot`: 134. Minus `WINDIR`, `PATHEXT`, `TEMP` or `TMP`: 0. The five plus more: 0, with the cache in `AppData\Local\npm-cache` | yes, line for line |
| 142012716393 / 142012717155 / 142012717467 | bb97e15 | `check` green on Windows (1059 passed, 8 skipped: the new exec, run_env and delegate tests and the depcruise and cargo-deny delegate tests all PASS), Linux and macOS | yes |
| 142012717395 / 142012717720 / 142012717866 | bb97e15 | `node_real` PASS on Windows (50.0 s, 0 skipped), Linux and macOS | yes |

The cited jobs ran at bb97e15. The two later commits change only docs and `work/`, and CI on the head commit is green as well.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | `exec::tests::strict_keeps_the_windows_names_on_windows_only_and_nothing_else` (pure `is_kept` and `child_environment` with `System::Windows` and `System::Unix`, runs on every system, fails before). On Windows: `tests/exec.rs` `strict_keeps_the_windows_names_with_their_values_on_windows_only`, which checks each value equals Codebase's and that the canary is absent, and `strict_reduces_path_and_the_environment_to_the_allowlist`, which checks the exact set. `tests/run_env.rs` `a_task_sees_exactly_its_allowlist_names_and_files` (exact set, values on Windows, decoys absent on Unix). `codebase-rules` `tests/delegate.rs` `the_windows_names_reach_a_task_on_windows_only`. "The delegate rules read the same constant" is true by the code: `crates/codebase-rules/src/delegate.rs:189` and `:215`, imported at `crates/codebase/src/exec.rs:17`. No test fails if the two lists drift apart (finding N1). | yes |
| J2 | `node_real` with the `cfg!(windows)` branch removed. It checks that `exec --strict node` prints the store path and a UUID, that `npm --version` and `npx --version` print 11.19.1 under `--strict`, and that a `codebase run` task prints a UUID. Green on all three systems at bb97e15 and at the head. Before the fix: 141975092853 (exit 134). | yes |
| J3 | `docs/exec.md` §`--strict` and `docs/run.md` each have their own table with the reason and evidence for each name (job id, Microsoft GetTempPath URLs), list the names examined and left out, and say Unix is unchanged. All commands are clean. | yes |

## What I tried to break

**Unix strict environment unchanged (invariant W1).** I built a scratch C program outside the repo that prints its sorted environment, and a scratch git repo with one workspace project and a task `show` that runs the program by absolute path. I ran both under `env -i` with `PATH`, `HOME`, `CODEBASE_HOME`, `TMPDIR`, `LANG`, `CODEBASE_X` and a set of decoys in several cases: `TEMP`, `SystemRoot`, `SYSTEMROOT`, `systemroot`, `WINDIR`, `windir`, `PATHEXT`, `TMP`, `tmp`, `Temp`, `ComSpec`, `CANARY` and a fake `GITHUB_TOKEN`. I compared the binary built from e67cf5a (before) with the one built from 1de59eb (after):

- `codebase exec --strict -- printenv`: exit 0 both. The 7 lines are identical after normalising the home path: `CODEBASE_HOME`, `CODEBASE_X`, `HOME`, `LANG`, `PATH=/usr/bin:/bin`, `TEMP=decoy-temp`, `TMPDIR`.
- `codebase run show --jobs 1`: exit 0 both. The 9 output lines are identical, with the same 7 variables.
- No Windows name other than `TEMP` (already in `KEPT` on every system) reached the child in either path, whatever its case. The invariant held.

**The "fails before" evidence (point 3).** The pure unit tests fail before the fix on Linux, which I reproduced. On Windows the integration tests were not run against the old code. But the failure before is shown on Windows twice: by MIS-0029's job 141975092853 on the same `node_real` path, and by the diagnostic job, which separates the variable that matters (`SystemRoot`) from the others. The Windows exec test asserts that `SystemRoot` is present with its value, so it cannot pass on code that drops it. I judge the evidence adequate. The one gap is the delegate side (N1).

## Point 1: `WINDIR` and `PATHEXT` removed from the delegate rules

**Not blocking.** W2 says "start from the five names" and "the smallest list that works … a name that is not needed is not added". J3 says "minimal". W1 says one list shared by exec, run and the delegate rules. A shared list of five would put `WINDIR` and `PATHEXT` into `exec --strict` and `run` with no evidence, which W2 forbids. A shared list of three narrows the delegate rules. The contract cannot have both. The coder chose the reading that J3 checks, and said so in the report. No milestone line is false and no AGENTS.md rule is broken.

What a delegate tool loses, concretely:

- **Starting the process itself: nothing.** CreateProcess appends only `.exe` to a name without an extension, and searches the system and Windows directories through GetSystemDirectory and GetWindowsDirectory, not through `WINDIR` or `PATHEXT` ([CreateProcessW](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw), Microsoft). Codebase finds the program itself with the `PATHEXT` of its own environment (`delegate.rs` `find_program`), so `.cmd` shims are still found.
- **`.cmd`-launched tools, and tools that spawn `cmd.exe`: nothing shown.** `cmd` defines `COMSPEC` and `PATHEXT` for the scripts it runs when they are absent. This is observed in CI since MIS-0026 and tolerated in `crates/codebase/tests/run_env.rs:99-103` (NB-0040). dependency-cruiser runs as `depcruise.cmd` → `cmd` → `node`, and its six delegate tests pass on Windows with the three names (142012716393). So do cargo-deny and the node/npm/npx checks.
- **What can break:** a program or script that reads `%WINDIR%` itself (for example a `.cmd` that calls `%WINDIR%\System32\…`), or a program that resolves a bare command name from `PATHEXT` without the default that `cmd` and most libraries fall back to. I found no Microsoft page that documents such a default, nor one that says a program needs `WINDIR`. The `cmd`, `set` and Environment Variables pages are silent on both. This risk is speculative and was not observed.

**Recommendation:** accept the three names. The owner should acknowledge in the mission's Log that `codebase check --delegates` on Windows no longer passes `WINDIR` and `PATHEXT`. If a delegate tool later fails without one of them, the fix is to add it with that failing check as evidence, under W2's rule, not to restore the old list wholesale. `WINDIR` is the more plausible of the two to come back (old `.cmd` scripts that use it), and `SystemRoot` holds the same value.

## Other checks

- Order: the tests (9f447c0) come before the fix (e429d38). The `node_real` restore (bb97e15) comes after the fix, as the contract requires: it cannot fail before on Linux, and its failure before on Windows is job 141975092853. The report names `on_windows_names_have_no_case_and_system32_comes_from_systemroot` as an existing test whose expectation changed (it now expects `SystemRoot` on Windows). This is the behaviour the mission changes, not a weakened assertion. No assertion was skipped.
- Every file touched is inside `touches` or `work/`. `crates/codebase-run/` is untouched (it reuses `exec::child_environment`). No decision was edited. The mission changed only in `status` and Log. No dependency was added. `examples/` is unchanged. No secret: the decoys are literal strings, and `GITHUB_TOKEN` appears only as a name in a negative assertion.

## Notebook candidates

- **N1, the "same constant" has no check that can fail.** `the_windows_names_reach_a_task_on_windows_only` only checks that the 3 names are present, so it passes with the old 5-name list too. `the_environment_is_strict` (`crates/codebase-rules/tests/delegate.rs:290`) still filters out all five old names. A future `WINDIR` added back to the delegate rules alone would pass every test. Fix: assert on Windows that `WINDIR` and `PATHEXT` are absent from a delegate child, and filter only `WINDOWS_SYSTEM_VARIABLES` in `the_environment_is_strict`.
- **N2.** `docs/exec.md` says "`cmd` … sets [PATHEXT/ComSpec] itself" without evidence. Cite `run_env.rs` `WINDOWS_SHELL_OWN` and the MIS-0026 CI observation, since no Microsoft page says so.
- **N3.** W1 asks for "a one-line comment" per entry. `SystemRoot` has two lines, and `TEMP` and `TMP` share one two-line comment. This is cosmetic.
- **N4.** The owner should acknowledge, in the Log or a decision, that the delegate rules on Windows narrowed from 5 names to 3 (Point 1).
- **N5.** Under `--strict` on Windows, npm's cache moves to `%USERPROFILE%\npm-cache`, because `LOCALAPPDATA` is not kept (diagnostic job 142008774371; also in the report). A user who runs npm both inside and outside Codebase gets two caches.
