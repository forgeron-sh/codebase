# MIS-0048 review (reviewer, light lane)

Verdict: **valid**. No blocking finding.

Reviewed: 2756f69 (tests), 93133ec (release), 7eb3e64 (shop change set to base 1.2.0), 88a5765 and 9f6e302 (mission status and Log), 8e2e61a (report), on `claude/optimistic-ptolemy-frzxhv`.

## Commands (at 8e2e61a)

| Command | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run --workspace --locked` | 1454 run, 1454 passed, 10 skipped |
| `cargo xtask shop --check` | exit 0 |
| `codebase check` (this repository) | conform: 0 errors, 0 warnings, 1 info, 16 rules |
| `codebase lock` (this repository) | "Pinned 2 layer(s)", `git status` clean afterwards: the committed root lock is what `codebase lock` writes |
| CI, Linux `check` | the run on 8e2e61a was cancelled by the next push (concurrency). The `check (blacksmith-4vcpu-ubuntu-2404)` job on the branch head 1699636 passed (run 47231680720, job 144700416816, completed 2026-12-03T23:58:31Z). 1699636 differs from 8e2e61a only in `work/` (MIS-0049 review and bookkeeping), so it covers this code. |

## Milestones

| Line | Covering check | Can it fail? |
|---|---|---|
| 1. `codebase new demo --shape simple --defaults` prints `base@1.1.0` | `base_layer_update::new_prints_base_1_1_0` (asserts `base@1.1.0` in the output of `new` with `--policy path:<tree>`); by hand: `Created demo2/ from base@1.1.0 + ts@1.0.0` | yes: with the tree's base set back to 1.0.0 it fails at line 157 |
| 2. End-to-end update from 1.0.0 passes, and fails on the old layer version | `base_layer_update::update_from_base_1_0_0_keeps_the_owners_files_and_adds_the_logo_and_the_answers`: `new` from the 1.0.0 fixture, README edited and committed, `update --to base@v1.1.0 --defaults`; asserts the 5 seeded files byte for byte, `kept` lines for exactly the 3 whose render changed, logo created, new answers defaulted, `owner` kept, lock at 1.1.0, `check-update` 0. Plus `the_tree_releases_base_1_1_0_with_a_changelog` and `..._takes_the_new_answers_from_a_file` | yes: mutation (tree's `layers/base/layer.toml` back to `1.0.0`, reverted after) makes 3 of 4 tests fail, the end-to-end one at line 236 (no `created docs/assets/logo.svg (new in base 1.1.0)`) |
| 3. `xtask shop --check`, `codebase check` of the repository and the full suite pass | run above | yes |

Constraints: `owner` handled (kept in answers, changelog says so; asserted at line 253). Changelog in the format of the rust one (asserted heading, `## 1.1.0`, `## 1.0.0`, mentions `owner`). Shop fixtures: see the next section.

## The orchestrator's shop change set decision (7eb3e64)

Checked against the mission Log entry (orchestrator edit under owner delegation). In `crates/codebase/tests/update_shop.rs` the 6 changed lines are only the strings `1.0.0 → 1.1.0` to `1.1.0 → 1.2.0` and `base@1.1.0` to `base@1.2.0` (in assertions, a message and the scripted agent's marker). No assertion removed, loosened, or changed in kind; no change to `support/shop_update.rs`. `tests/expect/update/shop-*.txt`, `tests/golden/update/shop/GUIDE.md` and `docs/update.md` change only version text. The change set's `layer.toml` changes only `version`; its `CHANGELOG.md` heading becomes `## 1.2.0` and gains the tree's real `## 1.1.0` section, which is right because the change set's file replaces the tree's. The change set's `layer.toml` still differs from the tree's only by the 1.2.0 additions (`ci_timeout`, `dependabot.yml`, the `package.json` patch).

## What I tried to break, outside the repository

Script in the scratchpad: a git policy repository whose tag `v1.0.0` holds the real `layers/` and `shapes/` of an old commit (with their rules, not the fixture) and `v1.1.0` those of HEAD; `codebase new --shape rust-workspace --defaults` from `v1.0.0`, owner commits, then `codebase update --to base@v1.1.0`. Run twice: old commit `daa7b16^` (the fixture's source) and `5faedf4` (the commit the mission names).

- A. The owner appends a line to **every** file that 1.0.0 seeds (README, LICENSE, SECURITY, CONTRIBUTING, CODE_OF_CONDUCT, SUPPORT, CLAUDE.md, `.github` templates, `codebase.toml`...), commits, `update --defaults`. Every seeded file of `base` is byte for byte the same after the update. The only seeded file that changed is `codebase.toml`, which the `rust` layer patches (rust 1.0.0 → 1.2.0 moved with the same tag): `merged`, the owner's line kept, the new tables added. `AGENTS.md` (managed region) gets the GUIDE line. Exit 0, `codebase check` 0, `check-update` "Up to date." Same at both commits.
- B. Edited README, `--answers` with `logo = ""`: README kept, `logo = ""` recorded, but `docs/assets/logo.svg` is still created. Same as `codebase new` with an empty logo (the file has no `when` in `layers/base/layer.toml`), so not a regression of this mission; notebook.
- C. Edited README and an own `docs/assets/logo.svg` committed before the update, no logo answer: both kept byte for byte, listed `kept docs/assets/logo.svg (seeded: yours since creation)`.
- D. Edited README, `logo = "assets/brand.svg"`: README kept, the default logo is still created at `docs/assets/logo.svg`; `check` 0. Same remark as B.

Nothing the owner wrote was lost in any run.

## Process checks

- Tests first: 2756f69 (tests) precedes 93133ec (release). 7eb3e64 changes tests after their commit (MIS-0017's `update_shop.rs`); it is named in the report and logged as the orchestrator's decision.
- Touches: every changed file is in `layers/base/`, `tests/`, `crates/codebase/tests/`, `examples/`, `docs/update.md`, `codebase.lock`, plus the mission's status and Log and `work/runs/`. No decision edited; the mission file changes only `status` and Log.
- `examples/` changes only in the two `codebase.lock` files, and `cargo xtask shop --check` passes; the root `codebase.lock` is what `codebase lock` writes.
- No dependency added (no `Cargo.toml` or `Cargo.lock` change). No secret in the diff (fixture holds layer templates and the Apache-2.0 text).

## Notebook candidates

1. `tests/fixtures/update/base-1.0.0/` is `layers/base` at `daa7b16^`, not at `5faedf4` as the Constraints say. The test's doc comment (`crates/codebase/tests/base_layer_update.rs:1-4`) and the report say why (last 1.0.0 commit, it carries the AGENTS.md GUIDE line that the changelog lists), and my run from the real `5faedf4` layers passes the same way. Worth one line in the mission Log when it closes.
2. `layers/base/layer.toml:97`: `docs/assets/logo.svg` has no `when`, so `new` and `update` seed it even when `logo` is empty or names another path (runs B and D). The question's help says "empty for none". A `when = "logo == 'docs/assets/logo.svg'"` or similar would match the help; a decision for the owner, not this mission.
3. Run C: a file the owner made before the update is listed `kept ... (seeded: yours since creation)`, although Codebase never created it. Wording only.
4. `base_layer_update::update_from_base_1_0_0_takes_the_new_answers_from_a_file` passes with the tree's base at 1.0.0 (the mutation above): it does not assert the version reached. Harmless, since the end-to-end test does.
5. Commit 9f6e302 is titled `docs(work): MIS-0048 review` but only edits the mission's status and Log, and the report lists it as "(review)". A misleading title for whoever reads the history.
