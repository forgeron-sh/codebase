# MIS-0098 report: an engine runs

## What was built

A capability a kind requires, whose engine resolves and has a `check` table over the project, is now a task of the plan named after the capability (`crates/x#format`). `codebase plan`, `run`, `explain hash` and `--affected` see it like any task; a contract task of the same name replaces it; a bad tool (CBK-0660), a bad regex (CBK-0662) or a `{config}` (CBK-0663) is said by the plan when the task is made. The key of such a task has one more component, `engine` (the capability, the engine, the mode, the digest of the engine file, the digest of the settings); every other key is unchanged. After each attempt, and after a cache hit from the replayed log, `codebase run` reads the task's output with the parser the table names, stamps the diagnostics with the capability, the engine and the pin of the tool, prints them after the summary as findings (CBK-0664) and writes them as `diagnostics` of the task in `codebase-run/1`. A parse error is CBK-0661 and never changes the exit code. The official files are in: `layers/base/capabilities/format.toml`, `layers/rust/engines/rustfmt.toml`, `base` 1.6.0 and `rust` 1.4.0 with their changelogs, and this repository requires `format` of `kind:library` and `kind:binary` (23 tasks, all passing in 1.5 s).

The first session (cut off by an API limit) did the contract, S1, the tests, K1 and K2. This session did K3 (`crates/codebase/src/run/engine.rs`, the capture in `process.rs`, `diagnostics` in `codebase-run`, the schema) and K4.

## Milestones and checks

| Milestone | Check |
| --- | --- |
| K1 engine tasks in the plan | `crates/codebase/tests/engine_plan.rs`, `crates/codebase-plan/tests/*` |
| K2 the key component | `crates/codebase/tests/engine_key.rs`, `crates/codebase-cache/tests/{key,why}.rs` |
| K3 the engine runs and is reported | `crates/codebase/tests/engine_run.rs` (a failing engine prints and writes its diagnostic after the summary; a clean one has none; CBK-0661 with the exit code kept in both directions; SARIF fallback at `codebase.toml`; a hit has the same diagnostics; real rustfmt on an unformatted and a formatted crate), `crates/codebase-run/tests/document.rs` (schema up to date) |
| K4 official files, dogfood, docs | `crates/codebase/tests/engine_dogfood.rs`, `capabilities_cli.rs`, `layers_rules.rs`; `cargo xtask shop` changed only the two `codebase.lock` of `examples/`; `codebase lock` committed; `codebase check --strict` exits 0 |

## Decisions in the room the mission left

- Spike S1 (first session): the `run` of `[format.check]` is `sh -c '<look for cargo in rustup's directory, exec cargo fmt --check -- --color never>'`, because the PATH of a task holds no `cargo`. `cargo fmt` with no `-p` checks the current package only.
- The parser reads the standard output, or the standard error when the standard output is empty, not both (NB-0127 N2).
- The pin in a diagnostic is the toolchain entry's (`1.93.0`), not the tool's own version (NB-0127 N3).
- A layer sets the engine of `format` in a fragment of the existing rule directory `rules/rust-toolchain-file/rule.toml` (NB-0127 N4).
- `codebase-run` depends on `codebase-diagnostic` (no new third-party crate); `set_diagnostics` is used instead of a field on `Seen`, so existing constructions are unchanged.
- The runner passes `root` as the canonical path of the repository, so an absolute path printed by a tool from a symlinked directory still becomes relative.

## Tests changed after their commit

- `engine_dogfood.rs`: the version of `base` is 1.6.0, not 1.5.0 (main had moved to 1.5.0 with MIS-0091 after the tests were written).
- `engine_key.rs`: two index expressions replaced by `get`, which clippy refuses in tests of this workspace.
- Outside this mission's own tests, because the tree's `base` is now 1.6.0 and `rust` 1.4.0: `base_layer_update.rs` (the three places that name the tree's version, and `RELEASE`), `update_shop.rs`, `tests/expect/update/shop-*.txt`, `tests/golden/update/shop/GUIDE.md`, `docs/update.md` and the `shop-v2` change set (base 1.7.0). This is the same move MIS-0091 made once; the stop condition on goldens of `tests/golden/` and `examples/` is about contracts that work today: only versions moved, no behaviour.

## What I could not do

- `cargo deny check` and `cargo xtask lint-selftest` are not run here (`cargo-deny` is not installed); the nightly workflow runs them. No new dependency was added (`Cargo.lock` gains only the `codebase-diagnostic` edge of `codebase-run`).
- The Markdown report, the GitHub annotations and checks, and the SARIF output of the diagnostics are left, as the mission says (NB-0127 N1).
- The workspace tests were not run (DEC-0065); I ran the tests of the crates I touched and of the tests that name the layers' versions.
