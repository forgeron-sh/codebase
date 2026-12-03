+++
id = "MIS-0043"
title = "The `rust` layer ships the cargo ecosystem, the tasks fmt, clippy, test and deny, and a `check` workflow"
initiative = "INI-0011"
status = "ready"
depends_on = []
decided = ["DEC-0030"]
touches = ["layers/rust/", "layers/base/", "examples/", "xtask/", "tests/", "docs/", "work/notebook/"]
risk = "T1"
needs_owner = []
+++

## Objective

A repository made by `codebase new <dir> --shape rust-workspace` and `codebase add crate <name>` has, with no hand edit: `[ecosystems.cargo]` (`projects = "members"`, `exact_versions` as the layer's policy says), so every crate is a project of `codebase workspace`; the tasks `fmt` (check only), `clippy` (`-D warnings`), `test` and, when `cargo-deny` is declared in the toolchain, `deny`, declared once for the kind `crate` (not once per crate); and `[workflows.check] steps = ["codebase:check", "fmt", "clippy", "test"]`. `codebase run check` then runs the whole thing as one graph, and `codebase plan check --affected --base <rev>` selects only what a change reaches.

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
