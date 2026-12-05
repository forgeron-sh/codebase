# MIS-0099 review (reviewer)

**Verdict: valid.** No blocking finding.

## CI

Head sha `76fa7c2ccb277bf64cce2d0b094fa69a27c89566`: check run 145763283131 `check (ubuntu-24.04)` completed `success` (this job runs fmt, clippy and the workspace tests); `scope`, `action`, `action-remote`, `checks-report` and the per-project jobs are `success`. Test counts are in the job log and were not copied here.

## New tests, run by name

- `cargo test -p codebase-rules --test capability_missing`: 7 passed.
- `cargo test -p codebase --test capability_missing_cli`: 8 passed.
- `cargo test -p codebase --test official_capabilities`: 1 passed.
- `cargo test -p codebase --test capabilities_cli`: 23 passed.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| K1 | `capabilities_cli`: selectors tests (`a_capability_is_required_only_of_the_projects_its_selectors_select`, `a_star_or_no_selector_selects_every_project`, `several_selectors_are_alternatives`) and the 20 earlier goldens; one function `capabilities::project_lines` serves both commands | yes |
| K2 | `capability_missing.rs` (7 tests: fields, engine that does not provide, ok/waived/no line, expired waiver, date switch and policy, rule-level waiver, staged) | yes |
| K3 | `capability_missing_cli.rs` (8 tests: warn then `--strict`/`--today 2027-03-01` fail, three ways out, json/sarif/text, staged, exit 2, status) | yes |
| K4 | `official_capabilities`, base/rust layer update, shop, dogfood tests in CI; `cargo xtask shop --check` and `check --strict` at the root, run by me below | yes |

## What I tried to break

Scratch repository outside the repo (two npm projects, fixture layer `fixture-caps`, kind `lib` requiring `lint`, today fixed at 2027-01-10):

- No waiver: one warning per project, exit 0.
- Waiver of `packages/a` expiring 2027-01-10 (today) or 2027-01-11: no finding for `a` (still active, the last day is inclusive). Expiring 2027-01-09 (yesterday): finding for `a`, message ends "its waiver ended on 2027-01-09". Matches the contract.
- `check --staged` with only a file of `packages/b` staged: only the finding of `b`.
- A kind requiring `nonexistent` (no layer defines it): CBK-0650 at load, no CBK-0326 finding.
- This repository: `codebase check --strict` exit 0; `examples/shop-rust`: `codebase check --strict` exit 0.

Nothing broke.

## Contract checks

- Every touched file is inside `touches` (including `docs/update.md` and `tests/fixtures/update/`, added to the contract in its Log before the first push). No decision edited; no dependency added; `examples/` changed only the two lock files, as `cargo xtask shop` writes them.
- Tests and code share commits (K2+K3 together); the report states it. No assertion weakened per the report; the existing tests changed only for the version and the `capabilities: &[]` field.

## Notebook candidates

- `capability.rs` fix text names two ways (engine, waiver); the contract asked for three, the `engine = "recommended"` form when the capability recommends one. Moot until MIS-0100 gives a `recommended_engine`; add it there.
- The `why` text reads "...an expiry This becomes an error on 2027-03-01." (missing full stop before the appended sentence); cosmetic, from `Meta`.
- The date 2027-03-01 is duplicated as a crate constant (`BECOMES_ERROR`); the report names it as a cost of the built-in choice.
