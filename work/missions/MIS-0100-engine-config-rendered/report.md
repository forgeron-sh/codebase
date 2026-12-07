+++
mission = "MIS-0100"
date = "2026-12-07"
minutes = 50
budget = 240
budget_exceeded = false
review = ["fs", "concurrency", "contract"]
verdict = "valid"
blocking = 0
cause = "none"
verified = [
  "S1: rustfmt 1.8.0 (Rust 1.93.0 stable) honours --config-path over a root rustfmt.toml; edition still from Cargo.toml",
  "K1: cargo test -p codebase --test engine_config (14 tests)",
  "K2: engine_key, codebase-cache key and why",
  "K3: 4 runs at once leave one file and no .tmp; same-digest file keeps its mtime; wrong content under a digest is replaced; a link in place of .codebase/engines is refused; git check-ignore and the seeded .gitignore line",
  "K4: explain_engine (10 tests, golden tests/expect/explain/engine-rustfmt.json, schema up to date)",
  "K5: codebase run format --no-cache 23 ok with rustfmt.toml deleted; codebase check --strict exits 0; cargo xtask shop changed only .gitignore, answers.toml and codebase.lock of the examples; codebase lock committed",
  "cargo fmt; cargo clippy --workspace --all-targets -- -D warnings",
  "cargo test --workspace: all pass except one broker test that fails now and then under load and passes alone",
  "python3 .nanofactory/check.py",
]
not_verified = [
  "cargo nextest (not installed in the session; cargo test used)",
  "Windows: drive and root checks of native_file are written but only Linux ran",
  "remote execution of a task whose rendered config is not on the remote machine",
]
deviations = [
  "files outside touches: crates/codebase-plan/src/ (explain.rs, EngineConfig), crates/codebase/tests/support/rustfmt.rs, tests/expect/explain/, tests/golden/update/shop/GUIDE.md, tests/expect/update/shop-clean.txt and shop-conflict.txt, tests/fixtures/update/shop-v2, docs/plan.md, docs/run.md, docs/update.md, work/tickets/triage/",
  "EngineKey literals in crates/codebase-cache/tests/key.rs and why.rs got config: None; assertions unchanged",
  "test changed after its commit: engine_config.rs, the tmp check matched the scratch dir /tmp and now looks for .tmp",
  "test changed after its commit: codebase-cache key.rs expects +40 bytes, not +32, because the digest is written with its 8-byte length",
  "tests naming layer versions updated: base_layer_update.rs, rust_layer_update.rs, update_shop.rs, engine_dogfood.rs",
  "shop-v2 and its goldens under tests/golden/update/ move from base 1.7.0 to 1.8.0 because the tree is 1.7.0: a golden the stop condition names changed, by layer versions only",
  "codebase-key/1 schema and the schema-1 corpus unchanged: the config digest is in the summary string of the engine component, and the corpus holds no engine component (the contract expected a schema and golden update)",
  "CBK-0663 also covers an unknown renderer name and a config path with a shell-significant character; CBK-0665 also covers an invalid value",
  "report.md written by the orchestrator from the coder's report: the coder's Write tool refuses report files in a sub-agent",
]
tickets_created = [
  "work/tickets/triage/MIS-0100-stray-tool-config-rule.md",
  "work/tickets/triage/MIS-0100-fmt-task-reads-rustfmt-toml.md",
  "work/tickets/triage/MIS-0100-broker-tests-flaky-under-load.md",
]
+++

## Summary

The settings of a capability are now rendered into the engine's own config. A pure renderer in `codebase-contract` (`render.rs`) holds the vocabulary of `format` and the `rustfmt-toml` renderer. Rendering happens when the task is made (`engine_tasks.rs`, with CBK-0665 to CBK-0668), and the plan's `EngineInfo` carries an `EngineConfig`. `EngineKey.config` writes the digest after `settings` only when there is one, so the keys of engines without a renderer are unchanged.

`run/engine.rs::write_configs` writes every config before any task, by `write_atomic` (temporary file then rename). It skips a regular file with the same bytes and refuses a link in the path.

`codebase explain engine` prints `codebase-explain-engine/1`, with its schema and golden.

Layers and this repository:
- The rust layer's rustfmt engine has `[config] render` and `--config-path "{config}"`.
- This repository moved `rustfmt.toml` into `[capabilities.format] settings = { line_width = 100 }`.
- The layers are now base 1.7.0 and rust 1.5.0, with their CHANGELOGs.
- `.gitignore` and the base layer's `.gitignore` ignore `.codebase/engines/`.
- Docs: capabilities, cache, cli, plan, run, update.

## Acceptance

| Check | Result | How it was checked |
| --- | --- | --- |
| S1 | pass | scratch workspace: `--config-path` with `max_width = 60` is honoured over a root `rustfmt.toml` of 200 (exit 1, diff wrapped at 60, indent 2); `let gen = 1;` is a parse error on edition 2024 and formats on 2018; works on stable |
| K1 | pass | `cargo test -p codebase --test engine_config` |
| K2 | pass, see deviations | `engine_key`, codebase-cache `key` and `why`; the digest is in the component's summary, not in a new schema field |
| K3 | pass | concurrency and link tests in `engine_config`, `git check-ignore` |
| K4 | pass | `explain_engine`, schema and golden |
| K5 | pass | `codebase run format`, `codebase check --strict`, `cargo xtask shop`, `codebase lock` |

## Notes

For the reviewer:
- The `native_file` check-then-read race is not closed. The file is read at its canonical path right after the check.
- The `fs`-trigger code is `run/engine.rs::write_config` and `engine_tasks.rs::read_native_file`.
- The `concurrency`-trigger test is `two_runs_at_once_leave_one_file_per_digest_and_no_temporary_file`.
