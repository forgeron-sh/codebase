+++
id = "MIS-0104"
title = "cargo-nextest and vitest run as the engines of `test`, and the rust and ts kinds require `test`"
status = "ready"
delivery = "DLV-0015"
decided = ["DEC-0071", "DEC-0072", "DEC-0073", "DEC-0018", "DEC-0019", "DEC-0092"]
closes = []
context = ["design/19-capabilities-and-engines.md", "docs/capabilities.md", "docs/tools.md", "registry/tools/README.md", "layers/base/capabilities/test.toml", "layers/rust/files/codebase.toml.j2", "work/missions/MIS-0103-clippy-engine-of-lint/report.md", "work/missions/MIS-0105-oxlint-engine-of-lint/report.md"]
touches = ["registry/tools/", "crates/codebase/tests/registry.rs", "crates/codebase/tests/engine_test.rs", "crates/codebase/tests/rust_layer_update.rs", "layers/rust/", "layers/ts/", "codebase.toml", "codebase.lock", "examples/", "docs/capabilities.md", "docs/tools.md", ".github/workflows/tools-real.yml", "work/missions/MIS-0104-test-engines/"]
mode = "afk"
review = []
depends_on = ["MIS-0101", "MIS-0103", "MIS-0105"]
budget = 180
+++

## Why

DLV-0015's exit criteria 1 to 3 need `test` as the last capability: cargo-nextest for Rust and vitest for TypeScript (design/19 §12.2 and §12.3). With this mission the rust and ts kinds require `format`, `lint` and `test`.

## Goal

1. **cargo-nextest.** `registry/tools/cargo-nextest.toml` is written from the vendor's primary sources, never from memory, with its section in `registry/tools/README.md` and its row in `crates/codebase/tests/registry.rs`.
   - `layers/rust/engines/cargo-nextest.toml` provides `test`: it runs the tests of the project's package from its directory.
   - It keeps the inputs of the layer's current `test` task, so that no change to them is a false cache hit.
   - The exit code is the verdict.
   - nextest does not run doctests (design/19 §12.3). The engine says so in a comment, and the report records whether this repository has doctests that would no longer run.
2. **vitest.** `layers/ts/engines/vitest.toml` provides `test`, running the vitest that the project's own dependencies pin. It shares the project's Vite config, which is why it was chosen (design/19 §12.2). Isolation stays on.
   - First, spike: can an engine task run a tool installed in the project's `node_modules` without a mechanism engines lack (installing dependencies before the task)?
   - If not, leave vitest out. Write a `QST` ticket in triage saying what is missing and what the options are. The mission is still done with cargo-nextest alone, and the ts kinds then do not require `test`.
3. **Layers.** The rust layer sets cargo-nextest as the engine of `test`, and its crate kinds require `test`. The ts layer does the same with vitest, if it is in. Each layer writes its entry under `## Unreleased` in its CHANGELOG and leaves `version` alone (DEC-0092).
4. **This repository** requires `test` of `kind:library` and `kind:binary`.

## Out of scope

- Removing the layers' `test` tasks or changing the `check` workflow (MIS-0102).
- A JUnit report of tests as results (DEC-0084: added with the first duty that needs a test report).
- Coverage.
- Jest or another runner.

## Acceptance

- [ ] `cargo nextest run -p codebase --test registry` passes with the new manifest or manifests checked against their hand-written tables.
- [ ] `cargo nextest run -p codebase --test engine_test` passes:
  - on a fixture crate with a failing test, `codebase run test` exits 1, and with a passing test it exits 0;
  - a second run with the cache is a hit;
  - changing `Cargo.lock` at the root is a miss;
  - the same holds for a fixture TypeScript project, if vitest is in.
- [ ] Real-tool tests are added to the network tests that `.github/workflows/tools-real.yml` runs. They are run once locally where the network allows, and the report says whether they ran.
- [ ] `codebase capabilities` on this repository says `test  cargo-nextest` for the libraries and the binaries. `codebase check --strict` exits 0.
- [ ] `cargo xtask shop` leaves `examples/` committed and strict-clean. `codebase lock` is committed. No layer `version` changes (DEC-0092).
- [ ] `docs/capabilities.md` and `docs/tools.md` say what changed. `cargo test --workspace` and `python3 .nanofactory/check.py` pass.

## Stop when

Done: the acceptance holds, the report has its front matter (and names the `QST` ticket if vitest was left out), and the status is `done`.

Stop early when:
- **cargo-nextest cannot be installed and verified with today's manifest format.** Set `human`, and say in the report what the format lacks.
- **running `codebase run test` on this repository with nextest fails tests that `cargo test` passes.** Set `problem`, list them, and do not change those tests.
- **the budget is spent.** Set `problem`.
