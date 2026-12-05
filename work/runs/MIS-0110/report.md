# MIS-0110 report (coder)

## What was built

The managed `check.yml` of `base`, when the composition has the layer `rust` (`rust_toolchain is defined`), now has a step `Install the Rust toolchain` (`run: rustup toolchain install`, with a comment on the race) after `codebase check --strict` and before `codebase run check`. Without the layer `rust` the render is unchanged (golden `check-without-rust.yml` untouched). `base` is 1.6.0 with its changelog entry; the root lock, `examples/`, the goldens and the shop-v2 fixture (now 1.7.0, its template carries the step too) follow. `docs/update.md` describes what `codebase update` does to a hand-patched `check.yml`.

## Milestones and checks

| Milestone | Check |
| --- | --- |
| J1 | `check_workflow` (count of `run: rustup toolchain install` is 1, order checkout < step < `codebase run check`, step named, no `rustup default`, no version, no third-party action; none without `rust`), `ci_install` (same on the `gh:` render, none for `simple`), goldens `check-with-rust.yml` and `check-from-release.yml` carry the step |
| J2 | `base_layer_update::the_tree_releases_base_1_6_0_with_a_changelog` (entry names `rustup toolchain install`, race, `rustup >= 1.28.0`, `patched by hand`), `new_prints_base_1_6_0`, `rust_layer_update`, `update_shop`, `layers_new`, `new_cli` pass; `cargo xtask shop --check` exits 0 |
| J3 (a) | `update_from_base_1_5_0_adds_the_toolchain_step_to_a_rust_repository` (`updated ... (no local changes)`, step once, before the tasks); `update_from_base_1_5_0_without_rust_leaves_check_yml_as_it_was` |
| J3 (b) | `a_step_added_by_hand_with_the_same_text_is_merged_and_appears_once` |
| J3 (c) | `a_different_step_added_by_hand_at_the_same_place_conflicts_with_markers` |

The 1.5.0 tree of J3 is built in the test from the tree: the template with the step block taken out and the version set to 1.5.0.

## What the merge did

- (b) identical step at the same place: clean (`Updated, no conflict.`, exit 0). The listing has no line for `check.yml`. The file equals the 1.6.0 golden, the step is there once.
- (c) another step (`run: rustup show`) at the same place: conflict, exit 1, `conflict  .github/workflows/check.yml (both changed lines 26-35)`. The file keeps both between markers (`<<<<<<< yours`, the hand step, `=======`, the layer's step with its comment, `>>>>>>> upstream base@1.6.0`). The update stays pending. `--abort` gives back the committed file; keeping both and `--continue` finishes (exit 0). No silent loss, so no stop condition. The changelog and `docs/update.md` say exactly this.

## Tests changed after their commit

Two assertions of my own new tests were wrong and fixed in `04a7332` (no assertion weakened): in J1, the line before `run:` was read wrongly as the step name (the cut falls mid-line); in J3 (b), `!listing.contains("conflict")` matched the text `Updated, no conflict.`, now `Updated, no conflict.` is asserted and `conflict  ` (the listing line) is refused.

## Decisions where the contract left room

Step placed after `codebase check --strict`, inside the existing `rust_toolchain` block. Shop-v2 fixture template got the same step so the simulated next version is a superset. Stale "1.4.0" mentions in `docs/update.md` (scenario 2 and intro) moved to 1.7.0.

## Not done

- The guard step (check run against the code before the change in a scratch worktree) was not done as a separate run: the J1 and J3 checks were red on the tests commit's tree (template without the step; the golden and changelog assertions failed) and green after.
- Workspace tests not run (per instructions); `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. `codebase check --strict` at the root: conform.
- The post-merge proof (a green first CI run on a runner) is the owner's.

## Notebook candidates

- The J3 tests derive the 1.5.0 template by cutting a text block from the 1.6.0 one; the next change to that block must keep the markers `TOOLCHAIN_STEP_FIRST_LINE` / `AFTER_STEP` in `base_layer_update.rs`.
- `codebase update` prints no line when a hand-patched file becomes identical to the new render (no `check.yml` line in case (b)); a possible `kept`/`merged` line needs `update.rs`.
- The shop-v2 fixture template is a copy of the tree's template: any change to the rust block of `check.yml.j2` must be copied there.
