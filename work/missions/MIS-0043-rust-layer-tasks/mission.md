+++
id = "MIS-0043"
title = "The `rust` layer ships the cargo ecosystem, the tasks fmt, clippy, test and deny, and a `check` workflow"
initiative = "INI-0011"
status = "done"
depends_on = []
decided = ["DEC-0030"]
touches = ["layers/rust/", "crates/codebase-template/", "crates/codebase-update/", "crates/codebase/src/scaffold.rs", "crates/codebase/src/update.rs", "crates/codebase/tests/", "examples/", "xtask/", "tests/", "docs/", "design/04-templates-and-update.md", "codebase.lock", "work/notebook/"]
risk = "T2"
needs_owner = []
+++

## Objective

A repository made by `codebase new <dir> --shape rust-workspace` and `codebase add crate <name>` has, with no hand edit: `[ecosystems.cargo]` (`projects = "members"`, `exact_versions` as the layer's policy says), so every crate is a project of `codebase workspace`; the tasks `fmt` (check only), `clippy` (`-D warnings`), `test` and, when `cargo-deny` is declared in the toolchain, `deny`, declared once for the kind `crate` (not once per crate); and `[workflows.check] steps = ["codebase:check", "fmt", "clippy", "test"]`. `codebase run check` then runs the whole thing as one graph, and `codebase plan check --affected --base <rev>` selects only what a change reaches.

## Engine change allowed (orchestrator, 2026-12-03, route A of the coder's block)

A layer can patch one key of a file today. This mission may let a patched file of `layer.toml` name **several key paths** (for example `patch = { toml_paths = ["kinds", "ecosystems", "tasks", "workflows"], merge = "deep" }`; the single `toml_path` keeps working). The lock records every key (`patches = ["rust:kinds", "rust:ecosystems", ...]`), `codebase update` merges each key three-way and keeps a key the owner already set, and the doc of the format says so. Nothing else of the engine changes. Because it changes how `update` treats an owner's file, the lane is `full` (risk T2): checks that guard it are replayed on the code before the change.

Also settled here, from the coder's report:
- cargo is found by a script per task that tries `$CARGO_HOME/bin`, `$HOME/.cargo/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, then exits 127 with a message (the strict PATH of `run` holds no cargo). The package name is read from the crate's `Cargo.toml`, not from the directory.
- The `deny` task skips with a clear line when `cargo-deny` is absent, and is not part of the `check` workflow unless the toolchain declares it.
- `[ecosystems.cargo]` carries `exact_versions = "all"` with warning severity as the layer's policy, to be confirmed by the owner (recommendation of the orchestrator).
- The commit that changes `layers/rust` re-pins this repository's `codebase.lock` with `codebase lock`.
- Acceptance check 4 includes this repository: its `[tasks.check]` must not collide with a workflow of the layer (CBK-0539), so the layer names its workflow `check` only in generated repositories, or this repository renames its own task; the coder chooses and says which.

## Why

On 2026-12-03 `codebase plan check` on a fresh Rust repository answered CBK-0522 ("the repository has no task") and `codebase workspace` listed one project, `.`, though two crates existed.

## Constraints

- Layer files only, plus the example regeneration (`cargo xtask shop`, committed diff) that the change forces. No change to the engine. A gap found in the engine is a note in `work/notebook/`, not a fix.
- Tasks use the cargo of the toolchain (`rust-toolchain.toml`, `codebase exec`), declare their inputs (sources, `Cargo.toml`, `Cargo.lock`, the toolchain file) and no output outside `target/`.
- The `rust` layer's version goes up (1.1.0) with a migration if `codebase update` needs one for existing repositories (a repository without `[ecosystems.cargo]` gets it; one that has it is not touched).
- Never edit a decision.

## Acceptance checks

1. In a temporary directory: `codebase new demo --shape rust-workspace --policy path:<this repo> --defaults`, `git init && git add -A`, `codebase add crate utils`, then `codebase workspace` lists the root and both crates; `codebase plan check` lists the tasks; `codebase run check` exits 0 (the generated crates compile).
2. Break one crate's formatting: `codebase run check` exits 1 and names `fmt` of that crate; `codebase plan check --affected --base HEAD` selects only that crate's tasks.
3. `codebase update` on a repository made by rust 1.0.0 brings the ecosystem and the tasks without touching a file the owner changed.
4. `cargo xtask shop --check` passes; `codebase check` of this repository passes.

## Out of scope

The remote cache, macOS and Windows runners, a Node or Python layer, the README (MIS-0044).

## Log

- 2026-12-03 created from the hand test of `demo-rust`.
- 2026-12-03 blocked by the coder before any commit of code. A layer can patch exactly one key of `codebase.toml` (`patch = { toml_path = ... }`, one per file, `crates/codebase-template/src/layer.rs` and `patch.rs`), and the `rust` layer already uses it for `kinds`. The objective needs three more top-level keys in the generated `codebase.toml` (`ecosystems`, `tasks`, `workflows`). The two layer-only routes fail: the contract fragments of `rules/` (merged through `extends`) are not read by `codebase workspace` (acceptance check 1), and they also reach Codebase's own repository, where a `[workflows.check]` collides with its `[tasks.check]` (CBK-0539, acceptance check 4); an `override = true` copy of the whole `codebase.toml` in `rust` duplicates the `base` template that MIS-0044 is changing now, and a seeded file is never merged by `codebase update` (acceptance check 3). The other route touches `layers/base`, which the launch of this run forbids. Needed from the owner or orchestrator: allow a small engine change (a list of patch keys per file), or say which other route to take. Detail and a verified draft of the tasks: `work/runs/MIS-0043/report.md`, NB-0070.
- 2026-12-03 unblocked by the orchestrator under the owner's delegation: the engine change above is allowed, risk raised to T2, status `ready`. The coder's block report is `work/runs/MIS-0043/blocked-1.md`.
- 2026-12-03 coder: done, to review. A patched file names several keys (`toml_paths`), each recorded in the lock and merged by update, which keeps a table the owner wrote under a newly patched key; rust 1.1.0 ships `[ecosystems.cargo]`, `fmt`, `clippy`, `test`, `deny` (skips without cargo-deny) and `[workflows.check]`, scripts that find cargo themselves; deny.toml ignores the private crates (NB-0080). Report text: `work/runs/MIS-0043/report.md` (given by the coder in its final message, the harness refused the write). Leftovers: NB-0083.
- 2026-12-03 review: valid, no blocking finding (`work/runs/MIS-0043/review.md`, CI run 47156773762 green on 98ed339, 1412 tests). Done. The owner points O1 to O4 and the notebook candidates are in NB-0084 and MIS-0047.
