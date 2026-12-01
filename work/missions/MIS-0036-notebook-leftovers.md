+++
id = "MIS-0036"
title = "Leftovers of NB-0053 to NB-0056: the tool commands refuse a merged workflow problem, exact step lines across layers, two tests that can fail"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0034", "MIS-0035"]
decided = ["DEC-0039"]
touches = ["crates/codebase/src/tool_common.rs", "crates/codebase/src/check.rs", "crates/codebase/src/extends.rs", "crates/codebase-plan/src/sources.rs", "crates/codebase-plan/tests/", "crates/codebase-store/src/latest.rs", "crates/codebase-store/tests/", "crates/codebase/tests/", "tests/fixtures/", "tests/expect/", "docs/cli.md", "docs/tools.md", "docs/plan.md", "docs/store.md", "docs/exec.md", "crates/codebase-tools/", "schema/codebase-tool-manifest-1.json", "registry/tools/README.md", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

The commands that load the contract through `tool_common::load_contract` (`tool add`, `tool check`, `tool outdated`, `setup`, `exec`, `doctor` where it loads it) refuse a workflow problem of the merged contract (CBK-0539) with exit 2, as `check`, `commit-msg`, `plan` and `run` do since MIS-0035. A step repeated inside a layer and again in a later layer points at its own line. Two tests that cannot fail today are made able to fail. The docs say what `commit-msg` does. Four questions the owner delegated on 2026-12-01 ("the most conservative") are settled as below (L4 to L6).

## Why

NB-0053 (the tool commands accept a merged workflow problem that `check` refuses), NB-0055 (an "escaped key" test with no escape; the index reader's results depend on `serde_json`'s `arbitrary_precision` staying off), NB-0056 (a step line across layers is not exact; `commit-msg`'s exit 2 undocumented). The owner asked for this mission on 2026-12-01; standing instruction: the most conservative choice that works cleanly, Windows must not regress.

## Constraints

- **L1, one check for every loader.** The workflow problems of the merged contract are checked once, by the function MIS-0035 exposed (`codebase_plan::workflow_errors`), at the one place both loaders reach after the merge of `extends` (in `extends.rs`, or a helper both `check.rs` and `tool_common.rs` call): no second implementation, the same diagnostics, the same rendering, exit 2. A contract with no merged workflow problem gives the same output and exit code as before for every command (the existing tests unchanged). Tests: the `workflow-layered` fixture of MIS-0035 (or a copy) through `tool check`, `setup --frozen --offline` (or the cheapest tool command that loads the contract without a network), and `exec`: exit 2, CBK-0539, the origin; each fails before (exit 0 or another code). `docs/cli.md` says which commands refuse a merged workflow problem with exit 2, `commit-msg` included.
- **L2, exact step lines across layers.** In `Sources::steps` (`crates/codebase-plan/src/sources.rs`), with layer 1 `ci = ["all", "all"]` and layer 2 `ci = ["x", "all"]` (and the merge's union without repeats described in NB-0053), each merged step points at the entry it comes from in the text it comes from. Write the rule in a doc comment. Test: that layout (fails before: step 1 points at layer 2). No change to the number or text of the errors otherwise.
- **L3, two tests that can fail.** In `crates/codebase-store/src/latest.rs`, the "escaped key" case holds a real JSON escape in the key (for example `"version"`), and fails if keys were compared before their escapes are decoded (show it by a temporary mutation, named in the report). A test fails if `serde_json`'s `arbitrary_precision` feature is turned on for the workspace (for example: a number in an index entry is passed over and `1e400` is still refused, or a check of the resolved features; pick the one that fails under the feature, and show it by turning the feature on in a scratch copy, not committed).
- Out of scope, left in the notebook: the help texts (`--help` absent, NB-0054), a deadline for a stalled handshake (NB-0055), steps on one line without a column (NB-0056), the Windows half of the K2 test (NB-0053).
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0035 (gated items, temporary directories only, decoys only there, never a real system path); `cargo fmt --all` before every push. CI runs only on pull requests: push, then say so; the orchestrator opens the PR.

- **L4, build metadata (NB-0049), decided: narrow `latest` only.** A version whose build metadata is not semantic-versioning build metadata (dot-separated, non-empty identifiers of `[0-9A-Za-z-]`) is not a candidate for `latest` (`candidate` in `crates/codebase-store/src/latest.rs`); it is skipped like a pre-release. The lock rule of exact versions (`docs/cli.md`) and explicit pins are unchanged, so no lock or contract valid today is refused. `docs/tools.md` states it. Test: `2.0.0+a+b` beside `1.0.0` gives `1.0.0`; `1.0.0+build.7` is still a candidate.
- **L5, two `{version}` in a `github-releases` tag (NB-0050), decided: refuse it as `git-tags` does.** The check of `crates/codebase-tools/src/parse.rs` that refuses more than one `{version}` for `git-tags` applies to `github-releases` too, with the same code and wording adapted; the schema regenerated, not edited by hand, if it expresses it. No manifest of `registry/tools/` or of the fixtures uses two (check and say so in the report); such a tag never resolved `latest`. Test: a `github-releases` manifest with `v{version}-{version}` is refused (fails before).
- **L6, two decisions recorded in the docs, no code.** Licence (NB-0050): the rule "no GPL, AGPL or LGPL" of `AGENTS.md` and `docs/tools.md` covers the dependencies built into Codebase, not the tools a repository downloads and runs; Bun stays, `licence` names Bun's own licence, and `registry/tools/README.md` says the binary links LGPL libraries (it already lists them) and that this was the owner's delegated decision of 2026-12-01. `docs/tools.md` states the scope of the rule in one sentence. `LOCALAPPDATA` (NB-0047): not kept under `--strict` on Windows (the smallest environment; npm works with its cache in `%USERPROFILE%\npm-cache`); `docs/exec.md` says it is a decision, not an oversight.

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
| J3 | the four decisions | L4 and L5 tests (fail before), L6 docs |
| J4 | two tests that can fail; nothing else changed | L3 with both mutations shown in the report; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check` clean; CI green on the three systems |

## Stop when

L1 needs the merge of `extends` to change, the network to be reached where it was not, or a dependency cycle between crates; a tool command's existing test must change its expected exit code for a contract with no workflow problem.

## Log

- 2026-12-01, coder: started on `claude/mis-0036-notebook-leftovers` from 0ae7cea. No spike.
- 2026-12-01, coder: J1 to J4 pass locally (nextest 1173 passed, 9 skipped; clippy, fmt, deny, lint-selftest, shop --check). L1: the merged workflow check is in `extends::load`, called by both loaders (`check.rs`, `tool_common.rs`): `tool add`, `tool outdated`, `setup`, `exec` and `doctor` now exit 2 on CBK-0539 (there is no `tool check` command). L3 mutations shown in a scratch copy. L5: no manifest of `registry/tools/` or the fixtures has two `{version}` in a `github-releases` tag. No stop condition met. Findings in NB-0057. The harness refused the coder writing `work/runs/MIS-0036/report.md`: its text is in the coder's reply. CI pending: it runs on the pull request the orchestrator opens; status stays `running`.
- 2026-12-01, orchestrator: CI green on the three systems at fee2a38 (`ci` 46635808296; `tools-real` 46635808333, real Node and Bun). Status `review`.
- 2026-12-01, reviewer (fresh, light lane, `work/runs/MIS-0036/review.md`, 78ed38b): valid, no blocking finding. fmt, clippy clean; nextest 1173 passed, 9 skipped. L1: 19 fixture repositories × 10 commands against `main`, 185 of 190 byte-identical, the 5 others the intended `workflow-layered` refusals. L2's replay matched the real merge on 118 012 random layouts of 1 to 4 texts, 0 mismatches. Both L3 mutations reproduced.
- 2026-12-01, orchestrator: done. The contract named a `tool check` command that does not exist (orchestrator defect); the coder tested `tool add`, `tool outdated`, `setup`, `exec` and `doctor`. The coder's report was refused to the coder by the harness and committed by the orchestrator from its text. The decisions of L4 to L6 were the owner's delegation of 2026-12-01 ("the most conservative"). Review candidates in NB-0058.
