# MIS-0019 report (tool lock)

Written by the orchestrator from the coder's final message (the coder's session could not create this file). Nothing below was re-verified by the orchestrator. The first coder run stopped `blocked` (the contract lacked `crates/codebase-contract/` in `touches` for `allow_tofu` and `platforms`); the contract was corrected on `main` (PR 31) and the coder resumed.

Status: `review`, branch `claude/mis-0019-tool-lock` at e2ffe63, base 78b5479. No pull request.

## Commits

9e8b0f0 and eeaf925 J1 tests; e3f82b6 J1 code; 8f2e819 J2 tests; 2034a0d J2 code; ce1b0ff J3 tests; d9ca7f9 J3 code; e2ffe63 status and Log.

## Results reported (Linux)

fmt clean; clippy clean; nextest 711 passed, 7 skipped; `cargo xtask shop --check` exit 0; `cargo deny check` ok. Not run: macOS, Windows.

## Milestones to checks

- J1: template `lock` tests (two-tool fixture round trip byte for byte; root lock, `examples/shop`, `examples/shop-rust` unchanged; unknown, missing and mistyped keys refused with line); `codebase-tools` `tool_lock` and `lock_schema`.
- J2: `lock_checks` (26 tests, one per check with code, key, line, message); `frozen` ok, missing tool and platform named; a lock with `linux-x64-gnu` verifies for it.
- J3: contract keys (validation, strictest-wins merge, regenerated `schema/codebase-1.json`); `check_tools` (missing entry, stale hash, TOFU, `allow_tofu = false` also from a layer); `update_tools` (update, conflict then `--continue`, conflict then `--abort`).

## Tests fixed after their commit

MIS-0018's `every_invalid_fixture_has_an_expectation_and_a_table_row` now skips `check-*.txt`; one fixture gained the `acme-tidy.version` file its `from` points at. The `check-*.txt` files were generated after reading the output; the tests commit asserts codes, severities, paths, lines.

## Run on the old code

`an_update_without_conflicts_keeps_the_tools` and `a_conflicting_update_and_then_continue_keep_the_tools` fail before the change; the `--abort` test passes before (git restores the tree).

## Deviations

`Cargo.lock`: `codebase-template`, `codebase-contract`, `codebase` depend on `codebase-tools`; `codebase-tools` depends on `sha2` (already in the workspace). `codebase-contract` validates platform ids against the one list. `codebase lock` (`extends.rs`) and `scaffold.rs` (`add`) were touched to keep `tools` when they rewrite the lock.

## Interpretations left to the owner

Lock model and reader/writer live in `codebase-tools`; `[[tool]]` written after `[[layer]]`, before `[files.*]`; the reader refuses structure only (values by `check_lock`, so `update` carries an entry it would flag); platforms matched by exact id; manifests for `check` looked for at `tools/<name>.toml` (none: not compared); `[toolchain.tools]` entries with `from`, `source` or `manager` have no lock entry; a tool locked at another version than the contract is CBK-0453; findings are one rule `tool-lock`, after the waivers, so a waiver does not apply; `[toolchain] platforms` of two layers joined without repeats, empty or unknown ids are CBK-0108 and CBK-0109; codes CBK-0441 to CBK-0455.
