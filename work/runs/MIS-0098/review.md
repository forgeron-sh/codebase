# MIS-0098 review

**Verdict: not valid.** One blocking finding: the Linux `check` job of the head is red on two tests the coder did not update.

Head reviewed: `23b8f25` (PR 82).

## CI cited

`check (ubuntu-24.04)`, job 145811884584, run 47564097844, sha `23b8f25`: **failure**, 2360 tests run, 2358 passed, 2 failed, 13 skipped (133 s). The other jobs of the run (`checks`, per-project, fan-a/b/c, `scope`, `action-remote`) are green. The two failures are in the finding below. I reproduced both locally.

## Blocking findings

**B1. `crates/codebase/tests/rust_layer_update.rs` still says `rust` 1.3.0 and `base` 1.5.0 (lines 151-159 and 201-203).**
- `the_tree_releases_rust_1_3_0_and_base_1_5_0_with_their_changelogs` fails: `rust: left Some("1.4.0"), right Some("1.3.0")`.
- `a_repository_of_rust_1_2_0_and_base_1_1_0_updates_cleanly_to_the_graph` fails: it expects `base 1.1.0 → 1.5.0` and `rust 1.2.0 → 1.3.0`, and the tree is now 1.6.0 and 1.4.0.
- The report says "tests that name the layers' versions" were run and lists `base_layer_update.rs` and `update_shop.rs` but not this file. It is not in the "tests changed" list. The mission requires the layers' versions and CHANGELOGs to move (K4), and the full CI job is red because of it.
- The fix is only in the test (names and versions), as `base_layer_update.rs` was done.

## New tests (run by name, local)

- `cargo test -p codebase --test engine_plan`: 8 passed
- `--test engine_key`: 6 passed
- `--test engine_run`: 7 passed (includes real `rustfmt` on an unformatted and a formatted crate)
- `--test engine_dogfood`: 5 passed
- `cargo test -p codebase-run -p codebase-cache -p codebase-plan`: all green

## Milestones and covering checks

| Id | Covering check | Judgement |
| --- | --- | --- |
| K1 | `engine_plan.rs` (fixture `tests/fixtures/engines/fx-engines`: required, not required, explicit task wins, CBK-0660, CBK-0662, `{config}` CBK-0663), `codebase-plan/tests/*` unchanged goldens | covered |
| K2 | `engine_key.rs`, `codebase-cache/tests/{key,why}.rs`; existing key tests unchanged | covered |
| K3 | `engine_run.rs`: printed after the summary, clean run has none, CBK-0661 with the exit code kept in both directions (`fmt-garbage` 1, `fmt-garbage-pass` 0), SARIF fallback, hit with the same diagnostics, real rustfmt per hunk; `codebase-run/tests/document.rs` for the schema | covered |
| K4 | `engine_dogfood.rs`, `capabilities_cli.rs`, `layers_rules.rs` pass. But the tree's version move is not followed by `rust_layer_update.rs` | **false in CI until B1 is fixed** |

## What I tried to break

Riskiest invariant: the report never changes the exit code, and a hit prints the same diagnostics. In a scratch worktree (outside the repository, since removed) I replaced the `rustfmt` `run` with a command that prints a valid unified diff and exits 0, ran `codebase lock`, then `codebase run format` on this repository's 23 format tasks. Result: exit 0, one `CBK-0664` finding per task, the run JSON has `diagnostics` on each task entry. With `--cache`, the second run exited 0 and printed the same findings (23 `CBK-0664` in both, identical text for the blocks I compared). I could not break it. The existing-keys invariant is covered by the unchanged key tests, which pass.

## Rules checked

- Tests were committed before the code (`0685ccd` before `ac83019`, `6c8fd19`, `9e56791`, `04bcc9a`).
- No new third-party dependency: `Cargo.lock` gains only the `codebase-diagnostic` edge of `codebase-run`.
- CBK-066x codes are only 0660 to 0664 (0663 and 0664 are inside the block, used by this mission).
- No decision edited. No real secret seen in the diff.
- `docs/update.md` is outside `touches` (it moved with the shop versions): small, noted below.

## Notebook candidates

- `docs/update.md` and `work/initiatives/INI-0015-*.md` are changed but not in `touches`; list them in the mission next time a version move is expected.
- `cargo deny` and `lint-selftest` were not run by the coder; the nightly runs them.
- The coder's rule to run "the tests that name the layers' versions" missed one file; a `rg '1\.5\.0|rust_1_3_0' crates/codebase/tests` before pushing would find them.
