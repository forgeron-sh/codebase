+++
id = "MIS-0048"
title = "The `base` layer is released as 1.1.0 with its changelog, so repositories made from 1.0.0 can update to the new README, licence choice and socle"
initiative = "INI-0011"
status = "review"
depends_on = []
decided = ["DEC-0030"]
touches = ["layers/base/", "layers/rust/", "examples/", "xtask/", "tests/", "crates/codebase/tests/", "docs/update.md", "codebase.lock", "work/notebook/"]
risk = "T1"
needs_owner = []
+++

## Objective

MIS-0044 changed most of `layers/base` (the README, the `Proprietary` licence, three questions, `SECURITY.md`, `CONTRIBUTING.md`, the logo) and left `version = "1.0.0"`. A repository made before that change records `base@1.0.0` and `codebase update` cannot tell that anything is new. Release the layer: `version = "1.1.0"`, a `layers/base/CHANGELOG.md` (the format of `layers/rust/CHANGELOG.md`) that says what changed, and the updates of everything that names the version.

## Why

The hand test of 2026-12-03 printed `Created demo3/ from base@1.0.0 + rust@1.2.0`: the rust layer was released twice since MIS-0043, `base` never. The first real use, migrating Ward and then the organisation, runs `codebase update`.

## Constraints

- Questions that `base` added (`description`, `github_org`) are new to a repository made at 1.0.0: `codebase update` must ask or default them like any new question (`--defaults`, `--answers`), and the seeded files (`README.md`, `LICENSE`, `SECURITY.md`, `CONTRIBUTING.md`) stay the owner's, as `seeded` means; `codebase update` brings only the files that are new (the logo, the questions' answers) and says which seeded files changed upstream. Test it end to end: `codebase new` from the 1.0.0 layers (a copy of `layers/base` at commit 5faedf4 under `tests/fixtures/update/`), then `codebase update` to 1.1.0 on a repository whose owner edited the README: the README is kept, the logo is added, the answers file gets the new questions, nothing the owner wrote is lost.
- `owner` is no longer asked (MIS-0044): an old answers file that has it must not make the update fail; say in the changelog what happens to it.
- Every expectation, golden guide and fixture that names `base 1.0.0` as the version of the real layer is updated by regenerating, not by hand where a generator exists (`cargo xtask shop`); the shop fixtures that carry their own copy of a layer keep their versions. A test that changed is named in the report.
- Re-pin this repository's `codebase.lock` with `codebase lock`. Never edit a decision.

## Acceptance checks

1. `codebase new demo --shape simple --defaults` prints `base@1.1.0`.
2. The end-to-end update above passes and fails on the old layer version.
3. `cargo xtask shop --check`, `codebase check` of this repository and the full suite pass.

## Out of scope

A migration that rewrites a seeded file; publishing a release.

## Log

- 2026-12-03 created from the hand test (`base@1.0.0` printed after MIS-0044).
- 2026-12-03 coder: blocked on a contradiction in Constraints. The shop update scenario (`crates/codebase/tests/update_shop.rs`, 5 tests) takes v1.0.0 from the layers of the tree and v2.0.0 from the change set `tests/fixtures/update/shop-v2/`, whose `layers/base/layer.toml` says `1.1.0`. With the tree at 1.1.0 the scenario becomes `base 1.1.0 → 1.1.0 available (patch)`. "The shop fixtures that carry their own copy of a layer keep their versions" forbids the clean fix (the change set's base becomes 1.2.0, its `CHANGELOG.md` heading `## 1.2.0`, and the transcripts `tests/expect/update/shop-clean.txt`, `shop-conflict.txt`, `tests/golden/update/shop/GUIDE.md` and `docs/update.md` say `base 1.1.0 → 1.2.0`; tried, only version text changes, all in touches); forcing the tree's base to 1.0.0 in `support/shop_update.rs` would be a workaround. Owner: allow shop-v2 base 1.2.0 (or say otherwise). Done so far: tests 2756f69, release 93133ec (version, CHANGELOG, examples, root lock); `base_layer_update` 4/4 green, `xtask shop --check` and `codebase check` green, the 5 shop tests red.
- 2026-12-03 orchestrator edit (under the owner's delegation): the base of the shop change set `tests/fixtures/update/shop-v2/` becomes 1.2.0, with the version text of `tests/expect/update/shop-clean.txt`, `shop-conflict.txt`, `tests/golden/update/shop/GUIDE.md` and `docs/update.md`; no workaround in `support/shop_update.rs`.
- 2026-12-03 coder: session branch merged (MIS-0049), locks and examples regenerated (no diff). Shop change set at base 1.2.0 (7eb3e64); its `CHANGELOG.md` also carries the real 1.1.0 section, since it replaces the tree's. Gate: fmt, clippy -D warnings, nextest 1454 passed / 10 skipped, `xtask shop --check`, `codebase check` conform. Status review.
