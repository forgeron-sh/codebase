+++
id = "MIS-0103"
title = "clippy runs as the engine of `lint` for Rust, and the rust layer requires `format` and `lint` of its crates"
status = "running"
delivery = "DLV-0015"
decided = ["DEC-0071", "DEC-0072", "DEC-0073"]
closes = []
context = ["design/19-capabilities-and-engines.md", "docs/capabilities.md", "docs/diagnostics.md", "work/missions/MIS-0098-an-engine-runs/report.md", "work/missions/MIS-0100-engine-config-rendered/mission.md", "layers/rust/engines/rustfmt.toml", "layers/rust/rules/rust-toolchain-file/rule.toml", "layers/rust/files/codebase.toml.j2", "crates/codebase-diagnostic/tests/fixtures/"]
touches = ["layers/rust/engines/clippy.toml", "layers/rust/layer.toml", "layers/rust/rules/rust-toolchain-file/rule.toml", "layers/rust/CHANGELOG.md", "layers/rust/kinds/", "codebase.toml", "codebase.lock", "examples/shop-rust/", "examples/shop/", "crates/codebase/tests/engine_clippy.rs", "crates/codebase/tests/rust_layer_update.rs", "work/missions/MIS-0103-clippy-engine-of-lint/"]
mode = "afk"
review = []
depends_on = ["MIS-0100"]
budget = 150
+++

## Why

DLV-0015's exit criteria 1 and 2 ask for two things. The rust layer must require `format`, `lint` and `test` of its crates. clippy must run as an engine through `codebase run check`, normalised, cached and reported, with no change to the Rust repository's files. MIS-0099 left the layer's requirements until engines existed. MIS-0098 made rustfmt the engine of `format`, and MIS-0100 gave engines a rendered config. This mission adds `lint` with clippy. `test` (cargo-nextest) is a later mission, because it needs a tool manifest.

## Goal

The rust layer ships `engines/clippy.toml`, which provides `lint` with `tool = "rust"`. Its `[lint.check]` table runs clippy on the package of the project's directory, with warnings denied. It reads the JSON messages with the existing `cargo-json` parser and keeps the inputs of the layer's current `clippy` task (the project's sources, the root `Cargo.toml`, `Cargo.lock`, `clippy.toml`, `.clippy.toml` and `rust-toolchain.toml`), so that no change to them is a false cache hit.

The layer sets clippy as the engine of `lint`, through the same fragment that sets rustfmt for `format`. Its crate kinds require `format` and `lint`. On a crate with a clippy warning, `codebase run lint` exits 1 and prints one diagnostic at the right path and line, with the clippy rule in its detail. On a clean crate it exits 0.

This repository requires `lint` of `kind:library` and `kind:binary`, as it already requires `format`.

## Out of scope

- Writing any code under `crates/` other than the new test file. The engine is data. If the engine cannot be expressed without a change of code, stop as below.
- `docs/capabilities.md`: MIS-0101 runs in parallel and edits it. Document the engine in the layer's CHANGELOG and in the comments of the engine file, and list the doc lines to add in the report.
- A clippy renderer, the `level` vocabulary and moving `clippy.toml` into the contract.
- `test` and cargo-nextest.
- Removing the layer's `clippy`, `fmt` or `test` tasks, or changing the `check` workflow (MIS-0102).
- `fix` mode.

## Acceptance

- [ ] `cargo nextest run -p codebase --test engine_clippy` passes:
  - parsing the clippy output already captured under `crates/codebase-diagnostic/tests/fixtures/clippy/` (read, not changed: MIS-0101 owns that crate in parallel) gives the expected diagnostics;
  - on a fixture crate with one warning, the real clippy run through `codebase run lint` exits 1 and reports one diagnostic with path, line and rule;
  - a clean crate exits 0 with none;
  - a second run with the cache is a hit with the same diagnostics;
  - changing the root `clippy.toml` is a miss.
- [ ] `codebase capabilities` on this repository says `lint  clippy` for the libraries and the binaries. `codebase run lint` passes on this repository, and `codebase check --strict` exits 0.
- [ ] `cargo xtask shop` regenerates `examples/shop-rust/` and `examples/shop/` (it extends the rust layer too), which stay strict-clean. `codebase lock` is committed.
- [ ] The rust layer's minor version and its CHANGELOG move. Tests that name the version (for example `crates/codebase/tests/rust_layer_update.rs`) are updated and named in the report.
- [ ] `cargo test --workspace` and `python3 .nanofactory/check.py` pass.

## Stop when

Done: the acceptance holds, the report has its front matter and the lines to add to `docs/capabilities.md`, and the status is `done`.

Stop early, with `problem` and what was tried, when:
- clippy cannot check the project's package alone from its directory in a one-line `run` (record the spike);
- the engine needs a change of code under `crates/`;
- a golden of `tests/golden/` changes for any reason other than the layer's version and the lock;
- the budget is spent.
