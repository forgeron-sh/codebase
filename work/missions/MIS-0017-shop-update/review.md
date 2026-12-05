# Review of MIS-0017 (light lane, T1), tip 00a1019 (292dbbf + report and Log)

Filed by the orchestrator from the reviewer's final message (the reviewer's session cannot write report files). Independent reviewer; the disk was 46 GB free before building; the reviewer's target directories and scratch copies were deleted.

## Verdict: valid

No blocking finding. J1 to J3 are backed by tests that can fail, and the reviewer made them fail. Four non-blocking weaknesses are below, none makes a milestone line false. The three-system CI runs (J3 "on the three systems", INI-0002 criterion 1) were seen neither by the reviewer nor by the coder: they must be read on the CI of `main`.

## Commands (Linux, own `CARGO_TARGET_DIR`)

| Command | Result |
| --- | --- |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run --workspace --locked` | 609 run, 609 passed, 7 skipped (matches the coder) |
| `update_shop` alone | 6 passed |
| `cargo xtask shop --check` | exit 0 |
| `cargo run -p codebase --locked -- check --strict` | exit 0 (0 errors, 0 warnings, 1 info, 16 rules) |

## Process checks

- One code commit (292dbbf), tests and fixtures only. Nothing under `crates/*/src`, `xtask`, `layers`, `shapes`, `examples` or `work/decisions` changed, so "tests before code" holds trivially. No assertion weakened.
- Every touched file is inside `touches`, except the mission Log and status and `work/runs/MIS-0017/report.md`, which are the orchestrator's. The mission diff is the status line plus Log entries; the contract is not edited.
- No dependency added (the only edit to `support/mod.rs` is `pub mod shop_update;`), no secret, no `unwrap` or `expect` in the new test files.

## Milestone table

| Line | Covering test (read) | Judgement |
| --- | --- | --- |
| J1 | `update_shop.rs::clean_update_of_the_untouched_shop` | true; see weakness 1 |
| J2 | `conflicting_update_stops_and_can_be_undone`: pins the exact output, counts exactly 2 `conflict` lines, checks the lock and `codebase.toml` unchanged, the marker block, `package.json` keeping the local value; after `--abort` the whole snapshot equals the pre-update one, including `git status --porcelain == ""` | true |
| J3 | `agent_finishes_the_update_from_the_guide_alone`, `agent_that_edits_a_file_it_was_not_given_is_refused`, `agent_that_leaves_a_marker_is_refused` | true, with the owner's reading of `--abort` |
| J4 | the Log, `cargo xtask shop --check`, `check --strict` | both commands exit 0; the Log has a table of 7 criteria, see judgement 6 |

## What the reviewer tried to break

All mutations ran in a scratch copy of the worktree with its own target directory.

1. Removed the `package.json` patch from the base `layer.toml` fixture: 5 of 6 tests fail.
2. Changed one expected line in `shop-clean.txt`: the `clean` test and the docs-quote test fail.
3. Resolution fixture drops the local `runs-on`, or the upstream `timeout-minutes`: the agent tests fail.
4. Engine mutation: `seeded()` in `crates/codebase-update/src/ownership.rs` overwrites a seeded file that upstream changed: 5 of 6 tests fail, but incidentally. The label stays `kept` and the test fails because the `noImplicitOverride` migration line disappears from the listing; the byte comparison of `tsconfig.base.json` did not catch it (weakness 1).
5. Engine mutation: `--abort` skips restoring `dependabot.yml` and one `CHANGELOG.md` (files the update wrote): `conflicting`, the marker test and the README test all fail.
6. Mutating the golden `GUIDE.md`: the `sed` pattern matched nothing, so this run proves nothing and was not redone. The guide-equals-golden assertion is a plain `assert_eq`.
7. Clean update twice with the built binary: the second prints `Up to date` and exits 0, with and without `--to`; `git status` clean, `check-update` exit 0.
8. Conflict, `--handoff`, `--continue` with markers left, then resolve, then `--continue`: the update exits 1 with 2 conflicts and the guide is written; `--continue` with markers exits 1 with `CBK-0421` naming `check.yml:10, 12, 15`; after the workflow is resolved, `--continue` succeeds although `package.json` was not edited, because its key conflict has no marker (MIS-0015's documented design, `NB-0001`); `.codebase/update/` is removed afterwards and `check-update` says `Up to date.`

## Judgements asked for

1. **J1's seeded comparison.** It catches an overwrite of a seeded file that upstream did not change (README and `.gitkeep` files, assuming they render identically at v2.0.0, not checked). Weakness, non-blocking: v2.0.0 changes only one seeded file, `tsconfig.base.json`, and it is in the exception set; its check is equality with the fresh v2.0.0 render, which a wrongful overwrite would also produce. The real protection is the pinned listing (`kept tsconfig.base.json` then two `migrated` lines), which catches it only by accident of the migrations. No seeded file with a local edit is changed upstream in any scenario: "update never overwrites a seeded file the user edited" is covered at the unit level in `codebase-update`, not end to end.
2. **J3 and `--abort`.** The test fails if `--abort` leaves anything the update wrote (mutation 5). For `README.md` it asserts exit 1 naming it, then `--abort` exit 0 with the exact message `Not part of the update, left as they are: M README.md`, and only then runs `git checkout -- README.md` and compares the whole snapshot. The owner's reading ("restores what the update wrote, and says what it leaves") is reasonable: `crates/codebase/src/pending.rs` lines 812-823 do exactly this on purpose, and INI-0002 criterion 4 ("byte-identical tree") is met by the conflicting update. Caveat: because the test runs `git checkout -- README.md` before comparing, it does not assert that the edit survived the abort, only that the message names it.
3. **Expected outputs and golden.** Hand-written by the test header's own account, and they match the real output of the binary. Nothing factually wrong: versions base 1.0.0 to 1.1.0 and ts 1.0.0 to 2.0.0, the six created files match `CREATED`, 2 conflicts, `ts` rightly listed beside `base` for `package.json` since `ts` creates it. The `.gitignore` regions change (`.idea/`, `coverage/`) is never asserted in content. The guide's "Why upstream changed" for `package.json` quotes the whole `ts` 2.0.0 changelog, mostly irrelevant to that conflict: guide behaviour, not an error.
4. **`shop-v2` fixtures.** The diff of each full copy against `layers/base` and `layers/ts` shows only the intended edits; the v1.0.0 side is the real `layers/` and `shapes/`, so the test is representative today. The copies drift silently if the layers change; nothing diffs them; the Log admits it.
5. **`rust 1.0.0 → 1.0.0` on the first line.** Confirmed in the real output; `check-update` and the guide (`rust 1.0.0 (unchanged)`) say otherwise, so three surfaces are inconsistent. Cosmetic; the expected file and `docs/update.md` now pin it.
6. **J4 table.** Each criterion cites tests that exist (`codebase-update`: `inputs`, `ownership`, `merge`, `merge_differential`, `plan`, `migrations`, `guide`; `codebase`: `check_update`, `update_cli`, `update_edges`, `update_migrations`, `update_continue`, `update_abort`, `update_handoff`; DEC-0051 accepted). `CBK-0412` appears in `inputs.rs`, `guide.rs` and `ownership.rs`; the command-step refusal is tested in both `migrations.rs` and `update_migrations.rs`; the check-update JSON schema is read in `check_update.rs`. **Criterion 6 is reinterpreted:** it says `examples/shop` is updated, the Log reads it as "the shop generated from a git policy by the same steps", because `examples/shop` extends `path:` layers so only the two-way fallback applies; the contract itself requires a git policy. **The three-system CI is unevidenced:** `ci.yml` covers Linux, macOS and Windows but no run is cited; criteria 1 and 5 and J3's "three systems" stay open until the CI is read.

## Findings

None blocking; all go to the notebook:

- `crates/codebase/tests/update_shop.rs:63-87` (J1 exceptions): the `tsconfig.base.json` exception gives a seeded-overwrite bug an escape hatch.
- `update_shop.rs:150-153`, `tests/support/shop_update.rs:96-143` and the fixtures: the full copies of layer files are unguarded against drift from `layers/`.
- The first line of the update says `rust 1.0.0 → 1.0.0`.
- The `.gitignore` regions content is not asserted.

## Notebook candidates

1. J1 has no seeded file that upstream changes and the user also edited: add a case so the end-to-end test proves "seeded is never overwritten", not just "unchanged when untouched".
2. A cheap guard for `shop-v2/files/layers/*/layer.toml` being full copies: a test that diffs them against `layers/` modulo the known edits, or an overlay mechanism.
3. Make the first update line say `rust 1.0.0 (unchanged)`, or omit unchanged layers, to match the guide (touches `docs/update.md` and `shop-*.txt`).
4. A key-patch conflict (`package.json`) lets `--continue` pass without a decision, because it carries no marker (`NB-0001`); consider an explicit acknowledgement in `--status`, or document it.
5. Windows: the tests normalise CRLF and use `Path::join`; only the CI can confirm.
6. Assert the `.gitignore` regions content (`.idea/`, `coverage/`) in J1, not only equality with a fresh generation.
