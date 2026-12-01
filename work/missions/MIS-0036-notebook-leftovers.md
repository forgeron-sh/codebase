+++
id = "MIS-0036"
title = "Leftovers of NB-0053 to NB-0056: the tool commands refuse a merged workflow problem, exact step lines across layers, two tests that can fail"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0034", "MIS-0035"]
decided = ["DEC-0039"]
touches = ["crates/codebase/src/tool_common.rs", "crates/codebase/src/check.rs", "crates/codebase/src/extends.rs", "crates/codebase-plan/src/sources.rs", "crates/codebase-plan/tests/", "crates/codebase-store/src/latest.rs", "crates/codebase-store/tests/", "crates/codebase/tests/", "tests/fixtures/", "tests/expect/", "docs/cli.md", "docs/tools.md", "docs/plan.md", "docs/store.md", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

The commands that load the contract through `tool_common::load_contract` (`tool add`, `tool check`, `tool outdated`, `setup`, `exec`, `doctor` where it loads it) refuse a workflow problem of the merged contract (CBK-0539) with exit 2, as `check`, `commit-msg`, `plan` and `run` do since MIS-0035. A step repeated inside a layer and again in a later layer points at its own line. Two tests that cannot fail today are made able to fail. The docs say what `commit-msg` does.

## Why

NB-0053 (the tool commands accept a merged workflow problem that `check` refuses), NB-0055 (an "escaped key" test with no escape; the index reader's results depend on `serde_json`'s `arbitrary_precision` staying off), NB-0056 (a step line across layers is not exact; `commit-msg`'s exit 2 undocumented). The owner asked for this mission on 2026-12-01; standing instruction: the most conservative choice that works cleanly, Windows must not regress.

## Constraints

- **L1, one check for every loader.** The workflow problems of the merged contract are checked once, by the function MIS-0035 exposed (`codebase_plan::workflow_errors`), at the one place both loaders reach after the merge of `extends` (in `extends.rs`, or a helper both `check.rs` and `tool_common.rs` call): no second implementation, the same diagnostics, the same rendering, exit 2. A contract with no merged workflow problem gives the same output and exit code as before for every command (the existing tests unchanged). Tests: the `workflow-layered` fixture of MIS-0035 (or a copy) through `tool check`, `setup --frozen --offline` (or the cheapest tool command that loads the contract without a network), and `exec`: exit 2, CBK-0539, the origin; each fails before (exit 0 or another code). `docs/cli.md` says which commands refuse a merged workflow problem with exit 2, `commit-msg` included.
- **L2, exact step lines across layers.** In `Sources::steps` (`crates/codebase-plan/src/sources.rs`), with layer 1 `ci = ["all", "all"]` and layer 2 `ci = ["x", "all"]` (and the merge's union without repeats described in NB-0053), each merged step points at the entry it comes from in the text it comes from. Write the rule in a doc comment. Test: that layout (fails before: step 1 points at layer 2). No change to the number or text of the errors otherwise.
- **L3, two tests that can fail.** In `crates/codebase-store/src/latest.rs`, the "escaped key" case holds a real JSON escape in the key (for example `"version"`), and fails if keys were compared before their escapes are decoded (show it by a temporary mutation, named in the report). A test fails if `serde_json`'s `arbitrary_precision` feature is turned on for the workspace (for example: a number in an index entry is passed over and `1e400` is still refused, or a check of the resolved features; pick the one that fails under the feature, and show it by turning the feature on in a scratch copy, not committed).
- Out of scope, left in the notebook: the help texts (`--help` absent, NB-0054), a deadline for a stalled handshake (NB-0055), steps on one line without a column (NB-0056), the Windows half of the K2 test (NB-0053), the licence, `LOCALAPPDATA` and the build-metadata questions.
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0035 (gated items, temporary directories only, decoys only there, never a real system path); `cargo fmt --all` before every push. CI runs only on pull requests: push, then say so; the orchestrator opens the PR.

## Spikes

None.

## Out of scope

See L3's last list. Any other merged-contract check.

## Context

NB-0053, NB-0054, NB-0055, NB-0056; MIS-0034 and MIS-0035 (Logs, `work/runs/`); `crates/codebase/src/check.rs` (`load_contract_with_fragments`, `merged_workflows`), `tool_common.rs` (`load_contract`), `extends.rs`; `crates/codebase-plan/src/lib.rs`, `graph.rs`, `sources.rs`; `crates/codebase-store/src/latest.rs`; `docs/cli.md`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the tool commands refuse a merged workflow problem | L1 tests (fail before), the existing tool, setup, exec and doctor tests unchanged and green, `docs/cli.md` |
| J2 | exact step lines across layers | L2 test (fails before) |
| J3 | two tests that can fail; nothing else changed | L3 with both mutations shown in the report; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check` clean; CI green on the three systems |

## Stop when

L1 needs the merge of `extends` to change, the network to be reached where it was not, or a dependency cycle between crates; a tool command's existing test must change its expected exit code for a contract with no workflow problem.

## Log
