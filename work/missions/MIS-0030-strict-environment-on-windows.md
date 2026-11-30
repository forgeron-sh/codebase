+++
id = "MIS-0030"
title = "The strict environment keeps what Windows needs to start a program"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0029"]
decided = ["DEC-0020", "DEC-0021", "DEC-0039"]
touches = ["crates/codebase/", "crates/codebase-rules/", "crates/codebase-run/", "tests/fixtures/", "tests/expect/", "docs/exec.md", "docs/run.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

On Windows, `codebase exec --strict` and the tasks of `codebase run` keep the few variables Windows itself needs to start a program, so that Node, npm and npx run under the strict environment there as they do on Linux and macOS. The list is one piece of data, shared by `exec`, `run` and the delegate rules, and each name in it says why it is there. Nothing changes on Unix.

## Why

MIS-0029 ran the real Node on the three systems and found that `codebase exec --strict -- node` aborts on Windows at start-up ("Assertion failed: ncrypto::CSPRNG(nullptr, 0)", exit 134; CI job 141975092853, NB-0045). The allowlist of `--strict` (`crates/codebase/src/exec.rs`, `KEPT`, the same on every system, from the MIS-0023 contract) has no `SystemRoot` and no `WINDIR`; NB-0033 had warned about it after MIS-0023. `codebase run` builds every task's environment from the same list (MIS-0026), so every Node task run by `codebase run` on Windows is expected to fail the same way. Meanwhile the delegate rules already keep `SystemRoot`, `WINDIR`, `PATHEXT`, `TEMP` and `TMP` on Windows (`crates/codebase-rules/src/delegate.rs`, `SYSTEM_VARIABLES`): two lists for one need. Forgeron cannot run `codebase run check` on a Windows machine or runner until this is fixed.

## Constraints

- **W1, one list.** The variables Windows needs are a single constant, used by `exec --strict`, by the environment of `codebase run`'s tasks and by the delegate rules; the coder puts it in a crate the others already depend on (no new dependency between crates if one already works; say which in the report). Each entry has a one-line comment saying what fails without it. On Windows these names are kept in addition to the existing allowlist, compared without case as the allowlist already is; on Unix the strict environment is byte for byte what it is today.
- **W2, the smallest list that works, proved on Windows.** Start from the five names of `delegate.rs`. A name is added only when a check on the Windows CI runner fails without it, or a primary source (Microsoft or Node.js documentation, cited with its URL in `docs/exec.md`) says a program needs it; candidates to examine include `ComSpec` (npm runs scripts through `cmd.exe`), `APPDATA` and `LOCALAPPDATA` (npm's cache and configuration), `PROCESSOR_ARCHITECTURE` and `NUMBER_OF_PROCESSORS`. A name that is not needed is not added. No variable that holds a credential or a token is ever kept, and nothing is kept by a prefix or a pattern except the existing `CODEBASE_`.
- **W3, the checks.** An offline test on every system: on Windows the child of `exec --strict` sees each name of the list (with the value of Codebase's own environment) and no name outside the allowlist and the list (a canary variable set in the test's environment is absent); on Unix the child sees exactly what it saw before (an existing test, unchanged, or a new one that fails if a Windows name leaks to Unix). The same through a task of `codebase run` (the `run_env` tests). The network test `crates/codebase/tests/node_real.rs` gets its full check back on Windows: its `cfg!(windows)` branch that asserts the abort is removed, `exec --strict -- node -e "..."` exits 0 and prints a value from `require('crypto').randomUUID()`, and `exec --strict -- npm --version` exits 0. A task of `codebase run` that runs `node -e` under the strict environment succeeds on the three systems in the `tools-real` job.
- **W4, the docs.** `docs/exec.md` and `docs/run.md` list the Windows names in their own table with the reason of each, and say the Unix list is unchanged. `docs/cli.md` if a help text changes.
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0029: items used only by Windows or Unix tests are gated or imported inside the test, generous time bounds, temporary directories only, no `#!/bin/sh`, decoys only in the test's own temporary directory, never a real system path written or linked.

## Spikes

None: the CI runner is the experiment. If the five names of `delegate.rs` are not enough and no added name makes Node start, stop (Stop when).

## Out of scope

- Hashing these variables into a cache key: there is no cache yet (INI-0004); they are passed, not hashed, as `docs/run.md` already says of the allowlist.
- The other items of NB-0033 (PATHEXT case, mixed separators, macOS code signatures, ARM runners) unless a check of this mission needs one.
- The other items of NB-0045 and NB-0046 (`json-index` latest, `setup` and `tar.xz`, CBK-0490's name).
- Bun (it waits for access to its GitHub releases; it takes the next free mission number).

## Context

NB-0033, NB-0045, NB-0046; `docs/exec.md` (`--strict`); `docs/run.md` (the environment of a task); `crates/codebase/src/exec.rs` (`KEPT`, `KEPT_PREFIX`); `crates/codebase-rules/src/delegate.rs` (`SYSTEM_VARIABLES`); `crates/codebase/tests/exec.rs`, `run_env.rs`, `node_real.rs`; `.github/workflows/tools-real.yml`; MIS-0023, MIS-0026, MIS-0029 (Logs and reviews).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | one list of the Windows system variables, used by exec, run and the delegate rules | `cargo nextest run -p codebase --test exec --test run_env` and `-p codebase-rules`: on Windows each listed name reaches the child, a canary does not; on Unix the child's environment is unchanged; the delegate rules read the same constant (fails before on Windows: the names are absent from `exec --strict`) |
| J2 | Node, npm and a `codebase run` task start under the strict environment on Windows | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real` with the Windows branch removed: `exec --strict -- node` prints a UUID, `npm --version` exits 0, a strict `codebase run` task running `node -e` succeeds; green in `tools-real` on Linux, macOS and Windows (fails before on Windows: exit 134) |
| J3 | the list is documented and minimal | `docs/exec.md` and `docs/run.md` give each Windows name and its reason (a failing CI check or a cited source); `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

Node or npm needs, under `--strict` on Windows, a variable that carries a credential or a user's token; making them start needs a shell or a change of how the command is found; the list cannot be shared without a new dependency cycle between crates.

## Log

- 2026-11-30, coder: started on `claude/mis-0030-strict-windows` from the contract commit 379fdd9. No spike: the Windows CI runner is the experiment; a temporary diagnostic in `node_real.rs` runs the store's `node` and `npm` with reduced environments to find what they need.
- 2026-11-30, coder: the diagnostic (job 142008774371) shows `SystemRoot` alone makes node, npm and npx start under the strict environment on Windows; without it they exit 134. The list is `SystemRoot`, `TEMP`, `TMP` (the last two from Microsoft's GetTempPath documentation); `WINDIR` and `PATHEXT` are left out, nothing failing without them. J1 to J3 green on the three systems (check 142012716393, 142012717155, 142012717467; tools-real 142012717395, 142012717720, 142012717866). Status `review`; report in `work/runs/MIS-0030/report.md`.
- 2026-11-30, owner decision (relayed by the orchestrator after the review, verdict valid): Windows is not a priority but must not regress, so the shared list is the five names the delegate rules had before the mission, `SystemRoot`, `WINDIR`, `PATHEXT`, `TEMP`, `TMP`, and the delegate rules lose nothing. `WINDIR` and `PATHEXT` are documented as kept for the delegate rules, not shown to be needed by Node or npm (job 142008774371). Fix round 1: `work/runs/MIS-0030/fix-round-1.md`. Status `review`.
- 2026-11-30, orchestrator: done. The fresh review (`work/runs/MIS-0030/review.md`, 040d89d) was valid with no blocking finding and recommended the three-name list; the owner's standing instruction (most conservative choice, Windows must not regress) kept the five names of the delegate rules instead, fixed in round 1 (f8addca to bd02c31) with N1 to N3 of the review; not re-reviewed, the round changed only that list, its docs and its checks, which fail on the three-name code. CI green on the three systems at bd02c31 (`check` and `tools-real`). Notebook: NB-0047.
