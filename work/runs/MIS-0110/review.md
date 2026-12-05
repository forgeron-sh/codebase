# MIS-0110 review (reviewer)

Reviewed head: `5af4dd2`. Verdict: **blocking findings** (1).

## Blocking finding

1. `layers/base/CHANGELOG.md:7` (the `## 1.6.0` entry, third bullet) writes the closing marker as `>>>>>>> upstream base@1.6.0`; the token `base@1.6.0` reaches the address heuristic of `crates/codebase/tests/layers_rules.rs:283` (`the_layers_hold_no_real_address_and_do_not_mention_jig_or_bench`): `base/CHANGELOG.md: `base@1.6.0`,` is not a placeholder address (`.invalid`)`. The Linux `check` job of `ci` fails on it, so the gate is red and J2 (a released `base` 1.6.0 with its changelog) does not pass the workspace tests. Fix in the changelog wording only (no `name@version` token in a layer text, for instance "the marker line that names upstream base 1.6.0"). `docs/update.md` also has `base@1.6.0` (line 124) but is not a layer text and is not scanned.

## CI cited

Run 47562378071, sha `5af4dd2`, `ci`. `scope`, `action`, `action-remote`, `checks-report`, `check / *` fan jobs: success. Linux job `check (ubuntu-24.04)`: **failure** at step `Tests`: 2332 tests run, 2331 passed, 1 failed (`codebase::layers_rules the_layers_hold_no_real_address_and_do_not_mention_jig_or_bench`), 13 skipped. Fmt and clippy: success. `Codebase checks itself` (plain and `--strict --delegates` with gitleaks) were skipped because `Tests` failed, so they are not yet seen on this sha. `check` verdict: red, one cause, fixed by the finding above.

## New tests, run by me

`cargo test -p codebase --test check_workflow --test ci_install --test base_layer_update`: check_workflow 3 passed, ci_install 14 passed, base_layer_update 11 passed. Also `update_shop` (4) and `rust_layer_update` (6) pass; `cargo xtask shop --check` exits 0 and leaves the tree clean. (The failing `layers_rules` test is not among the mission's named tests, which is why it passes for the coder's list.)

## Milestones

| Line | Check read | Result |
| --- | --- | --- |
| J1 | `check_workflow` and `ci_install` assert one `run: rustup toolchain install`, order checkout < step < `codebase run check`, none without `rust`; goldens `check-with-rust.yml`, `check-from-release.yml` carry the step | holds |
| J2 | `base_layer_update::the_tree_releases_base_1_6_0_with_a_changelog`, `new_prints_base_1_6_0`, `update_shop`, `rust_layer_update`, `layers_new`, `new_cli`; `xtask shop --check` | holds in the named tests; the changelog breaks `layers_rules` (finding 1) |
| J3 a/b/c | three tests in `base_layer_update.rs`, all pass; (c) asserts a conflict with markers | holds |

## What I tried to break

Outside the repository (scratch dir): rendered `codebase new` from a `git archive` of the contract commit `5e79055` (1.5.0) and from the branch, for shapes `simple` and `rust-workspace`, each with `codebase_install` = release, `none` and a custom command.
- `simple` (no layer `rust`): `check.yml` byte-identical to 1.5.0 in the three cases (`cmp`).
- `rust-workspace`: in all three cases there is exactly one `run: rustup toolchain install`, after `actions/checkout` and after the install step if any (`none`: no install step, the toolchain step is still there), before `codebase run check`. The step sits in the `rust_toolchain` block, independent of `codebase_install`. Not broken.
- Hand-patched merge claims (changelog, `docs/update.md`): read against tests (b) clean and once, (c) conflict with `<<<<<<< yours` / `>>>>>>> upstream base@1.6.0`, exit 1; the tests pass, the text matches. I did not re-run a separate manual merge.

## Other checks

- Tests committed before code: `c9de582` (tests), `04a7332` (two own assertions fixed, named in the report), `0c93cc4` (code). No assertion weakened or skipped.
- Shop-v2 fixture moved to 1.7.0: `layer.toml`, `CHANGELOG.md` heading, template with the step; `tests/expect/update/shop-*.txt`, `tests/golden/update/shop/GUIDE.md` and `docs/update.md` all say 1.6.0 → 1.7.0. No stale `1.6.0` left as the "next version" (grep over fixtures, expect, golden, docs).
- `examples/` changed only as `cargo xtask shop` regenerates it (the check is clean). Lock `base` 1.6.0 with a new tree hash. No dependency change, no secret in the diff, no decision or mission contract edited (only the mission's status and Log).
- Not done by me: replay on old code (the checks guard a feature, not a fix).

## Notebook candidates

- `tests/expect/update/shop-clean.txt` and `shop-conflict.txt` changed but are not in the mission's `touches` (the contract lists `tests/golden/update/`, not `tests/expect/update/`), and the contract's "Stop when" says a test or golden outside `touches` stops the mission. They had to change with the fixture move (MIS-0091 did the same); the contract lint missed the path. Not blocking: no milestone line is made false. Add `tests/expect/update/` to the contract template for a `base` release.
- `layers_rules` scans layer texts for `name@version` tokens: a changelog can never write `base@x.y.z`. Worth a line in `work/prompts/coder.md` or the contract template for layer releases.
- The coder's own candidates: the J3 tests cut the 1.5.0 template by text markers (`TOOLCHAIN_STEP_FIRST_LINE` / `AFTER_STEP`); `codebase update` prints no line when a hand patch becomes identical to the new render; the shop-v2 template is a copy of the tree's template.

Note: while I reviewed, an uncommitted fix of that line and `work/runs/MIS-0110/fix-round-1.md` appeared in the shared working tree (the coder's). I did not commit or check them; they are for the narrow check of `review-2.md`.
