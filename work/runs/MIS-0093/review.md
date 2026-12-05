# MIS-0093 review (reviewer)

**Verdict: valid.** No blocking finding.

Head reviewed: `354dadb1404ad44e3365ddd333471a50a920d56f` (PR 78).

## CI

Run 47546086853 (`ci`, full run), job `check (ubuntu-24.04)` (145754973819): completed, success, on the reviewed sha. The Tests step ran 2206 tests (nextest).

## New tests, run by me (scratch worktree outside the repo, own CARGO_TARGET_DIR)

- `cargo test -p codebase-contract --test capabilities --test json_schema`: 29 passed (capabilities) and 8 passed (json_schema), 0 failed.
- `cargo test -p codebase --test capabilities_cli`: 20 passed, 0 failed.

## Milestones

| Id | Covering check | Judged |
| --- | --- | --- |
| J1 | `codebase-contract/tests/capabilities.rs` (unknown key, unknown placeholder, unknown parser, `provides` with no capability, disallowed mode) and `json_schema.rs` (two schemas in step) | true |
| J2 | same test file, contract section: waivers (no expiry, no owner, past, over maximum), unknown name with suggestion, `codebase-1.json` in step | true |
| J3 | `capabilities_cli.rs`: one test per level, swapped `extends` order, `recommended`, locked (exit 2), post-merge name error for `capabilities`, `check`, `plan` | true, with the CBK-0120 caveat below |
| J4 | `capabilities_cli.rs`: golden table and JSON validated against `codebase-capabilities-1.json`, `--project`, exit 2, `check --strict` on this repository; `docs/capabilities.md`, `docs/cli.md` present | true |

## What I tried to break

A real git repository with a local layer (`path:` plus `codebase lock`) whose `capabilities/other.toml` defines `name = "format"`. Result: exit 2, CBK-0655 naming the file and the fix, nothing printed on stdout, nothing written beyond my own `codebase.toml` and `codebase.lock`. The layer's file-name rule holds.

## Known points, judged

- **CBK-0120 for the override, CBK-0121 for waiving a locked capability.** The mission text says CBK-0121 for the override "as for rules". Rules use CBK-0120 for an override and CBK-0121 for a waiver of a locked rule (`merge.rs`), so the coder followed the existing meaning. The text is loose, no milestone line is false (J3 asks for a refusal, exit 2). Not blocking; the owner may amend the mission wording.
- **Codes CBK-0650 to CBK-0655.** Searched `origin/main` and every remote branch (crates, docs, design): no use of CBK-0650..0699 outside this branch, so no collision today. The contract crate's block moves forward on its own; the risk stays if MIS-0090/91/92 later pick the same range. Not blocking; the notebook has it (NB-0123).
- **Selectors validated but not applied; regex patterns not compiled.** The mission asks for them parsed and validated, and "nothing run"; applying selectors and compiling regexes belong to the runner (MIS-0098). Not blocking.

## Rules checked

- Tests committed before code in each of J1 to J4 (test commit, then feat commit). J4 tests were green when written, as the report says.
- No dependency added (no Cargo.toml or Cargo.lock change). No decision or mission contract edited (the mission diff is status and log). `examples/` untouched. No secret in the diff.
- Existing contract goldens unchanged (empty tables skipped).

## Notebook candidates

1. `crates/codebase/src/check.rs` is touched (new `load_everything`) but is not in the mission's `touches`. It is the shared loader, so the change is needed; the `touches` of MIS-0093 should list it.
2. The mission text for the locked override code (CBK-0121 vs CBK-0120) should be corrected to match `merge.rs`.
3. Check the CBK-065x range against MIS-0090/91/92 when they merge.
