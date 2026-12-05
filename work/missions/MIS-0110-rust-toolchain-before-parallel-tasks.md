+++
id = "MIS-0110"
title = "The generated `check.yml` installs the toolchain of `rust-toolchain.toml` once, before `codebase run check` runs its tasks in parallel, and `base` is released as 1.6.0"
initiative = "INI-0011"
status = "done"
depends_on = []
decided = ["DEC-0018", "DEC-0065"]
touches = ["layers/base/", "codebase.lock", "examples/", "tests/golden/ci/", "tests/golden/update/", "tests/fixtures/update/shop-v2/", "crates/codebase/tests/", "docs/update.md", "work/initiatives/INI-0011-a-new-repository-is-usable.md", "work/notebook/", "work/runs/MIS-0110/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

When the composition has the layer `rust` (the template's existing condition `rust_toolchain is defined`, the same one that renders `checks: write` and the step `codebase run check`), the managed `.github/workflows/check.yml` of the layer `base` has a step that runs `rustup toolchain install` before the step `codebase run check`. Without the layer `rust` the file is unchanged. The layer `base` goes from 1.5.0 to 1.6.0 with its `CHANGELOG.md` entry, and the changelog and `docs/update.md` say what `codebase update` does to a `check.yml` that was patched by hand with such a step.

## Why

On a fresh GitHub runner the toolchain pinned by `rust-toolchain.toml` is not installed. `codebase run check` runs `fmt`, `clippy` and `test` of each crate in parallel; each `cargo` goes through the rustup proxy, which installs the same toolchain in each task at the same moment, and the installs race on `~/.rustup/downloads`:

```text
error: component download failed for clippy-x86_64-unknown-linux-gnu: could not rename 'downloaded' file from '/home/runner/.rustup/downloads/<hash>.partial' to '/home/runner/.rustup/downloads/<hash>': No such file or directory (os error 2)
```

Seen on forgeron-sh/minifactory PR #161, the first CI run after `codebase new --into-existing` with `base` and `rust` read at v0.2.0 (`base` 1.4.0): the three tasks of the first crate failed in 0.8 s. That repository patched its `check.yml` by hand in the same pull request. This breaks the outcome of INI-0011 ("`codebase new` followed by `codebase run check` works ... in CI").

Since rustup 1.28.0, `rustup toolchain install` with no argument installs the active toolchain, the one `rust-toolchain.toml` names, with its components and targets. Rust is delegated to rustup (DEC-0018): the step calls rustup, it does not reimplement it.

## Constraints

- The template stays in `layers/base/files/.github/workflows/check.yml.j2`, under the existing condition `rust_toolchain is defined`. The layer `rust` keeps its version 1.3.0 (it does not own `check.yml`, and its files do not change).
- The step is one `run: rustup toolchain install`, with a `name` and a short comment saying why (parallel tasks race on a first install). It comes after the checkout and before `codebase run check`. No third-party action, no `rustup default`, no version written in the workflow: the version stays in `rust-toolchain.toml`.
- The render without the layer `rust` is byte-identical to the 1.5.0 one (goldens `check-without-rust.yml` unchanged).
- `base` 1.6.0 is a minor version (a managed file changes, no question, no migration). The update fixture `tests/fixtures/update/shop-v2/` simulates the next version of `base` as 1.6.0 today: move it to 1.7.0 the way MIS-0091 moved it from 1.5.0 to 1.6.0, with the golden of the shop's update guide.
- `cargo xtask shop` regenerates `examples/`, `codebase lock` updates the root `codebase.lock`; nothing in `examples/` is edited by hand.

## Out of scope

- `codebase setup` installing the Rust toolchain, a cache of `~/.rustup` in the workflow, a step for the layer `ts`.
- A warning printed by `codebase update` about a hand-patched `check.yml` (that needs `crates/codebase/src/update.rs`): the changelog and `docs/update.md` say it.
- Releasing a tag of Codebase (post-merge, the owner's).

## Context

- `layers/base/files/.github/workflows/check.yml.j2`, `layers/base/layer.toml`, `layers/base/CHANGELOG.md`.
- `crates/codebase/tests/check_workflow.rs` (renders and goldens of `tests/golden/ci/`), `crates/codebase/tests/ci_install.rs`, `crates/codebase/tests/base_layer_update.rs` (the release of the tree version, updates from older versions, `a_local_change_of_the_managed_workflow_is_merged_with_the_new_one`), `crates/codebase/tests/update_shop.rs`.
- `docs/update.md` (the paragraphs on `base` 1.2.0 to 1.4.0 and the conflict scenario).
- MIS-0091 (commit `fb457dc` and its fixture move to 1.6.0) for how a `base` release is done in this tree.

## Spikes

None. rustup's no-argument `toolchain install` (rustup >= 1.28.0) is documented behaviour; the step cannot be run without a runner, the gate does not run it either. The post-merge step below is the real proof.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | With the layer `rust`, the rendered `check.yml` has exactly one step whose `run` is `rustup toolchain install`, after the checkout and before `codebase run check`; without the layer `rust` it has none and the render is the 1.5.0 one. The goldens `check-with-rust.yml` and `check-from-release.yml` (if it has the layer `rust`) carry the step. | `cargo test -p codebase --test check_workflow` and `--test ci_install`, new assertions on the order of the steps and their count |
| J2 | The tree releases `base` 1.6.0: `layer.toml` says 1.6.0, `CHANGELOG.md` has a `## 1.6.0` entry that names `rustup toolchain install`, the race it prevents, rustup >= 1.28.0, and what `codebase update` does to a `check.yml` patched by hand; `codebase new` prints `base@1.6.0`; the root `codebase.lock`, `examples/` and the shop-v2 fixture (now 1.7.0) follow. | `cargo test -p codebase --test base_layer_update --test update_shop --test rust_layer_update --test layers_new --test new_cli`; `cargo xtask shop` leaves no diff |
| J3 | An update from `base` 1.5.0 to 1.6.0 of a Rust repository: (a) with no local change, `check.yml` is `updated` and gets the step; (b) with the same step added by hand at the same place (the minifactory case when its text is identical), the merge is clean and the step appears once; (c) with a different step added by hand at the same place (for instance `run: rustup show`), the result is what the three-way merge gives, asserted by the test (a conflict with markers, or a clean merge with both steps), and `docs/update.md` and the changelog say that same result. | new tests in `crates/codebase/tests/base_layer_update.rs` |

## Stop when

- The three-way merge of case (b) or (c) gives a result that cannot be described in one sentence of the changelog (for instance a silent loss of the hand-written step): record the output in the Log and stop, `blocked`.
- A golden or a test outside `touches` must change: record which and stop.

## Log

- 2026-12-05, orchestrator: contract written from the owner's report (minifactory PR #161) and linted against `work/prompts/contract.md`: touches cover the layer, the lock, examples, goldens, the shop-v2 fixture and the update docs; every check runs on the branch; one crate family, three milestones. Post-merge step (owner): after the next release of Codebase, the first CI run of a fresh `codebase new` Rust repository on a GitHub runner is green; until then the fix is proven by render only.
- 2026-12-05, coder: J1-J3 done on the branch (commits c9de582, 04a7332, 0c93cc4). Merge of case (b): clean, step once, no listing line. Case (c) (`run: rustup show`): conflict with markers, exit 1, update pending; documented in the changelog and `docs/update.md`. Report in `work/runs/MIS-0110/report.md`.
- 2026-12-05, orchestrator: review of 5af4dd2 found one blocking finding (`base@1.6.0` in the 1.6.0 changelog, read as an address by `layers_rules`; the `check` job was red on it alone). Fix round 1: 3f02045. The fixture move also changed `tests/expect/update/`, which `touches` did not list (a contract defect, not blocking; NB-0127 N1). Leftovers in NB-0127.
- 2026-12-05, orchestrator: review-2 `valid` (06f5585); `ci` run 47563133868 on 06f5585 green in full (fmt, clippy, workspace tests, `codebase check`, `--strict --delegates`). Set `done`; the merge is the owner's. Post-merge step unchanged (first CI run of a new Rust repository after the next release).
