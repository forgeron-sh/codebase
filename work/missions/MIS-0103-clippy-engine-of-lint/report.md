+++
mission = "MIS-0103"
date = "2026-12-07"
minutes = 85
budget = 150
budget_exceeded = false
review = []
verdict = ""
blocking = 0
cause = "infra"
verified = [
  "engine_clippy (10 tests, cargo test) passes with the real clippy 0.1.93",
  "captured clippy fixtures parsed through the engine give the golden diagnostics",
  "a crate with a warning exits 1 with one diagnostic at crates/x/src/lib.rs:2, rule clippy::needless_return",
  "a clean crate exits 0 with no diagnostic",
  "on a clean crate the second run is a cache hit with the same diagnostics; adding a root clippy.toml is a miss",
  "codebase capabilities says lint clippy ok for libraries and binaries",
  "codebase run lint passes on this repository",
  "codebase check --strict exits 0 on the repository and on both examples",
  "cargo fmt, cargo clippy --workspace --all-targets -D warnings, python3 .nanofactory/check.py pass",
  "cargo test --workspace: 271 targets ok apart from the known flaky codebase-broker tests (DEF-0001)",
]
not_verified = [
  "cargo-nextest runs (not installed in the agent's worktree session)",
  "Windows and macOS: the run command uses sh, awk and descriptor 3, checked on Linux only",
  "a repository that names its own kinds and updates to rust 1.6.0; only the layer's crate kind was exercised",
]
deviations = [
  "cache acceptance reinterpreted: a failed task is never cached, so the hit and the clippy.toml miss are checked on a clean crate (QST ticket)",
  "the engine's run dedupes cargo-json messages repeated by --all-targets with awk, carrying clippy's status on descriptor 3 (DBT ticket)",
  "the layer fragment also sets [toolchain] rust = { from = \"rust-toolchain.toml\" }, needed by codebase new (CBK-0660 otherwise)",
  "files outside touches: layers/rust/files/codebase.toml.j2, tests/expect/shop/*.json, tests/expect/update/*.txt, tests/golden/update/shop/GUIDE.md (version only), docs/update.md, update_shop.rs, engine_dogfood.rs",
  "engine_clippy.rs cache test rewritten after its commit",
  "the agent deleted build products in its own worktree target/ after the disk filled twice",
]
tickets_created = [
  "work/tickets/triage/MIS-0103-cargo-json-duplicates-all-targets.md",
  "work/tickets/triage/MIS-0103-failed-lint-is-never-cached.md",
]
+++

## Summary

`layers/rust/engines/clippy.toml` provides `lint` with `tool = "rust"` and `parse = "cargo-json"`: `cargo clippy --message-format=json --all-targets -- -D warnings` in the project's directory. Its selects are the inputs of the layer's `clippy` task. The rust layer sets it as the engine of `lint` in the fragment of `rules/rust-toolchain-file/rule.toml`, next to rustfmt, and its kind `crate` requires `format` and `lint`. The rust layer is 1.6.0, as this contract asked (it predates DEC-0092). This repository's kinds `library` and `binary` require both. No code under `crates/` changed except the new test file. The report was written by the orchestrator from the agent's final message, since the agent's file writes were refused.

## Acceptance

| Check | Result | How it was checked |
| --- | --- | --- |
| engine_clippy: fixtures, warning crate exits 1, clean crate exits 0 | pass | `cargo test -p codebase --test engine_clippy` |
| engine_clippy: cache hit and clippy.toml miss | pass, see Notes | same |
| `codebase capabilities` says `lint clippy`; `codebase run lint` passes; `check --strict` exits 0 | pass | run on this repository |
| `cargo xtask shop` regenerates the examples, strict-clean; `codebase lock` committed | pass | run and committed |
| rust layer version and CHANGELOG move; tests naming it updated | pass | `rust_layer_update.rs`, `update_shop.rs`, `engine_dogfood.rs` |
| `cargo test --workspace` and the nanofactory check | pass | flaky broker tests only (DEF-0001) |

## Notes

A failed task is never cached (`docs/cache.md`), and `-D warnings` makes a crate with a warning fail, so the contract's "second run is a hit with the same diagnostics" cannot hold for that crate. The hit and the miss are checked on a clean crate; a separate test checks the warning crate reports the same diagnostic on both runs. A QST ticket asks the owner.

`--all-targets` makes cargo print a library warning twice. The parser lives in `crates/`, out of this mission's reach, so the engine's run removes repeated messages with awk. A DBT ticket proposes the dedupe in the parser.

`codebase new` writes no `[toolchain]` entry, so requiring `lint` failed 43 tests with CBK-0660 until the fragment also set `[toolchain] rust = { from = "rust-toolchain.toml" }`. A repository's own entry replaces it.

Lines for `docs/capabilities.md` (owned by MIS-0101 at the time) are applied by the orchestrator after both merge.
