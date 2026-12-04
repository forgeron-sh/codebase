+++
id = "MIS-0053"
title = "The layers and CI use the graph: `rust` 1.3.0 checks in parallel behind a gate, `base` 1.2.0's `check.yml` publishes the steps, and Codebase's own CI shows them on a pull request"
initiative = "INI-0012"
status = "done"
depends_on = ["MIS-0052"]
decided = ["DEC-0057", "DEC-0058", "DEC-0059", "DEC-0063", "DEC-0064", "DEC-0056", "DEC-0030", "DEC-0039"]
touches = ["layers/rust/", "layers/base/", "crates/codebase-template/", "crates/codebase-update/", "crates/codebase/src/scaffold.rs", "crates/codebase/src/update.rs", "crates/codebase/tests/", "examples/", "xtask/", "tests/fixtures/update/", "tests/fixtures/run/", "tests/expect/", "tests/golden/", "codebase.lock", "codebase.toml", ".github/workflows/ci.yml", ".github/workflows/scope.sh", "docs/run.md", "docs/ci.md", "docs/update.md", "docs/examples.md", "design/04-scaffold-and-update.md", "Cargo.lock", "work/notebook/", "work/runs/MIS-0053/"]
risk = "T2"
needs_owner = []
+++

## Objective

1. **`rust` 1.3.0.** Its `check` workflow becomes a graph (DEC-0057): `codebase:check`, `fmt`, `clippy` and `test` with no order between them, and a gate `checks` that needs the four. `clippy` and `test` no longer declare `outputs = ["/target/**"]`: it is cargo's incremental state, shared by every crate, not their result (DEC-0063 7). A changelog says so; `codebase update` from 1.2.0 brings it, and keeps a workflow or a task the owner changed, as MIS-0043 and MIS-0047 made it.
2. **`base` 1.2.0.** The generated `.github/workflows/check.yml` keeps `codebase check --strict` and, when the composition has a `check` workflow, adds a step `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github`, with the job permission `checks: write`. It never adds `--cache` (DEC-0064). The install of `codebase` stays MIS-0045's (DEC-0056).
3. **Codebase's own CI** shows the report on its pull requests: a job runs `codebase run check` (the binary built from the commit) on a small fixture repository with a fan-out, a matrix, a `when` skip and a gate, with `--report-md "$GITHUB_STEP_SUMMARY" --checks github`, and fails when posting fell back on a pull request of this repository.

## Why

INI-0012's first and third exit criteria: a new Rust repository runs `fmt`, `clippy` and `test` together behind a gate, and the report is published on GitHub by the workflow the layers generate (DEC-0059 9). Dropping `/target/**` from the outputs now saves a second release of `rust` for the cache (DEC-0063: overlapping outputs make a task uncacheable). T2: it changes files that `codebase update` writes into users' repositories, and a CI job that writes check runs with a token.

## Constraints

### L1. `rust` 1.3.0

- `layers/rust/files/codebase.toml.j2`:
  ```toml
  [workflows.check]
  steps = [
    "codebase:check",
    "fmt",
    "clippy",
    "test",
    { id = "checks", targets = [], needs = ["codebase:check", "fmt", "clippy", "test"] },
  ]
  ```
  (or the multi-line form MIS-0050's Log shows the pinned `toml` reads). `clippy` and `test` lose `outputs`; nothing else of the tasks changes (their scripts are MIS-0049's).
- `layers/rust/layer.toml` version 1.3.0, `CHANGELOG.md` `## 1.3.0` (the gate, the outputs, why, that no migration is needed, what an owner who changed the workflow or a task sees: `kept`), no migration unless the update cannot bring the change without one (then a data migration of `docs/migrations.md`, and the Log says why).
- `codebase update` from `rust` 1.2.0: the `[workflows.check]` key patched by `toml_paths` (merge `deep`) becomes the new one when the owner did not change it; an owner's changed `steps` is kept and reported as MIS-0047 reports a kept table; `outputs` removed from the layer's `clippy` and `test` disappears from the repository's tables the layer generated, and stays in a table the owner wrote. The update's three-way merge of a TOML array whose new value holds a table is checked, not assumed: if `codebase-update` cannot merge it value by value, it is fixed there (in `touches`), with tests.

### L2. `base` 1.2.0

- `layers/base/files/.github/workflows/check.yml.j2`: when the composition has a `check` workflow, the job gets `permissions: { contents: read, checks: write }` and, after `codebase check --strict`, a step `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github`; without one, the file is rendered as today. The composition has a `check` workflow when the `rust` layer is in it, detected as `base`'s README detects the `rust` layer (the `rust_toolchain` answer, MIS-0044); a layer that later declares a `check` workflow extends that condition. The comment about installing `codebase` stays where MIS-0045 will put its step; if MIS-0045 has merged first, its install step is kept as it is and the new step goes after `codebase check --strict`.
- `layers/base/layer.toml` 1.2.0 and `CHANGELOG.md` `## 1.2.0`. `codebase update` from 1.1.0: the managed `check.yml` is updated (a local change of the managed workflow is merged or conflicts as `docs/update.md` says).
- **The shop's change set stays above the tree** (the trap of MIS-0048): `tests/fixtures/update/shop-v2/`'s own `base` becomes 1.3.0 (its `layer.toml`, its `CHANGELOG.md` heading, with the real 1.2.0 section carried as MIS-0048 carried 1.1.0's), and only the version text of `tests/expect/update/shop-clean.txt`, `shop-conflict.txt`, `tests/golden/update/shop/GUIDE.md` and `docs/update.md` changes with it. No workaround in `crates/codebase/tests/support/`.

### L3. Examples and Codebase itself

- `cargo xtask shop` regenerates `examples/shop` and `examples/shop-rust`; the diff is committed, never edited by hand (`docs/examples.md`). `codebase.lock` of this repository is regenerated by `codebase lock` if the layers' hashes are in it.
- Codebase certifies itself with its own layers (`codebase.toml` extends `path:layers/base` and `path:layers/rust`): `codebase check` stays conform, and `codebase plan check` on this repository shows the gate.

### L4. The CI job

- `.github/workflows/ci.yml` gains a job `checks-report` on Linux, on pull requests and pushes to `main`: it builds the binary (`cargo build -p codebase --locked`, the cache of the other jobs), copies `tests/fixtures/run/checks-report/` to a temporary directory, makes it a git repository there, and runs `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github` in it. The fixture has a fan-out of three fast steps, a `project` matrix over two projects, a step skipped by `when`, a gate, and no step that fails. The job has `permissions: { contents: read, checks: write }`, passes `GITHUB_TOKEN` to that step only, and fails when the run's standard error holds the fallback code of `--checks github` on a pull request whose head repository is this one (a pull request from a fork has a read-only token and is expected to fall back: the job then passes).
- `scope.sh`'s reduced runs: the job follows the rule of the other `check` jobs (skipped when the commit differs only in `work/`, `design/` or `research/`).

### L5. Common

The rules of `AGENTS.md`; no new dependency; the CI portability lessons; `cargo fmt --all` before every push; the full gate once before `review`.

## Spikes

None.

## Out of scope

The install of `codebase` in the generated CI and the release of the binary (MIS-0045); a `ts` layer workflow; a matrix in the layers' workflows (the docs may show one); `--cache` anywhere (DEC-0064); posting from Codebase's own `gate` job; changing the tasks' scripts.

## Context

DEC-0057, DEC-0058, DEC-0059, DEC-0063 7, DEC-0064 6, DEC-0056; `docs/update.md` (patch by key, `kept`), `docs/migrations.md`, `docs/examples.md`, `docs/run.md`, `docs/ci.md`; MIS-0043, MIS-0044 (the README's detection of `rust`), MIS-0047 (`kept`), MIS-0048 (the shop change set above the tree), MIS-0049; MIS-0045 (do not edit it; its install step); `layers/rust/`, `layers/base/`, `xtask/shop/`, `crates/codebase/tests/rust_layer_tasks.rs`, `base_layer_update.rs`, `update_shop.rs`; `.github/workflows/ci.yml`, `.github/workflows/scope.sh`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a new Rust repository runs the graph | `cargo nextest run -p codebase --test rust_layer_tasks` (extended): `codebase new` with `base` and `rust` then a crate, then `codebase plan check --format json` shows the four steps and the gate `checks` needing them; `codebase run check --json` runs `fmt`, `clippy` and `test` with no barrier between them (their start times overlap when `--jobs` allows: asserted on the run JSON with `--jobs 4`) and the gate is `success`; with a formatting error `fmt` fails, `clippy` and `test` still end (no barrier), and the gate is `failure`; the plan of `clippy` and `test` has no `outputs`. |
| J2 | the updates from `rust` 1.2.0 and `base` 1.1.0 | `cargo nextest run -p codebase --test rust_layer_update` (new) and `--test base_layer_update` (extended): a repository made from `rust` 1.2.0 and `base` 1.1.0 fixtures updates cleanly to 1.3.0 and 1.2.0 (the workflow is the graph, `outputs` gone, `check.yml` has the new step and permission); one whose owner changed `[workflows.check]` keeps it and the update prints the `kept` line; one whose owner wrote their own `[tasks.clippy]` with `outputs` keeps it; `codebase check` passes after each update. |
| J3 | the generated `check.yml` | `cargo nextest run -p codebase --test new_cli` (or the existing golden of the workflow): the rendered `check.yml` with `rust` has `checks: write`, `codebase check --strict`, then the `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github` step, and no `--cache`; without `rust` it has no `codebase run` step and no `checks: write`; both equal their goldens. |
| J4 | examples, shop, Codebase itself | `cargo xtask shop --check` clean after the regeneration is committed; the shop update tests (`update_shop`) pass with the change set's `base` at 1.3.0 and only version text changed in their expected files; `codebase check` on this repository is conform; `codebase plan check` on this repository lists the gate. |
| J5 | the report on a real pull request | the `checks-report` job of `ci.yml` is green on the mission's pull request, its step summary shows the table, and the pull request's checks list shows one check run per instance of the fixture (`check / fan-a`, `check / per-project (packages/a)`, ...); the report links the run. The job's own failure condition is shown to work by one commit on the branch that removes `checks: write` (the job fails), reverted after. |
| J6 | documented, nothing else changed | `docs/run.md` and `docs/ci.md` show the `rust` workflow and the CI step; `docs/update.md` the new versions; the changelogs; the full gate of MIS-0050 J5 clean. |

## Stop when

- `codebase update` cannot bring the new workflow (an array holding a table) to a repository from `rust` 1.2.0 without a change to the three-way merge that alters the result for any existing update test.
- The template cannot tell whether the composition has a `check` workflow without a new template feature.
- The `checks-report` job needs a secret other than `GITHUB_TOKEN`, or a permission wider than `contents: read` and `checks: write`.
- MIS-0045's lines in `check.yml.j2` would have to change.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0056, DEC-0059, DEC-0063); `blocked` on `depends_on` (MIS-0052).
- 2026-12-04, coder: done, status `review`. rust 1.3.0 and base 1.2.0 released, the update from 1.2.0 and 1.1.0 needs no change to `codebase-update`, `checks-report` job added to ci.yml, Codebase gets its own `[workflows.check]` (its task `check` renamed `suite`). The report was handed back in the coder session (the harness did not allow writing report.md).
- 2026-12-04, orchestrator: review round 1 valid. J5 failure condition shown on PR #60: commit d854e72 removed `checks: write`, `checks-report` went red with CBK-0549 (403, 0 of 7 posted; run 47352190132), then reverted. Leftovers in NB-0103.
