+++
id = "MIS-0000"
title = "Rust workspace, lints, CI and the xtask"
initiative = "INI-0001"
status = "done"
depends_on = []
decided = ["DEC-0001", "DEC-0004", "DEC-0035"]
touches = ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rustfmt.toml", "clippy.toml", "deny.toml", ".config/", "xtask/", "crates/", ".github/workflows/", ".gitignore"]
risk = "T1"
needs_owner = []
+++

## Objective

An empty but strict Rust workspace that builds, lints, tests and runs `cargo deny` in CI on Linux, macOS and Windows, with the crate boundaries of `design/11` §1 already enforced. After this mission every other mission only adds code.

## Why

The lints and the crate boundaries are cheap on day one and expensive to retrofit. A workspace that is green from the first commit gives every later milestone the same safety net.

## Constraints

- Layout and policy follow `design/11` §1, §2 and §6. Create only the crates the first initiative needs: `codebase-contract`, `codebase-model`, `codebase-ecosystems`, `codebase-vcs`, `codebase-rules`, `codebase-template`, `codebase-report` and the binary `codebase` (clap, composition root, nothing depends on it). The other crates of the design appear with their own missions.
- `rust-toolchain.toml` pins `1.93.0`, the version Fonderie pins. If rustup cannot install it, stop and ask rather than pinning something else.
- `[workspace.lints]`: `unsafe_code = "forbid"`; clippy deny on `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `let_underscore_must_use`, `allow_attributes`, `wildcard_enum_match_arm`, `dbg_macro`, `todo`, `unimplemented`. Every crate sets `[lints] workspace = true`.
- All dependency versions exact in `[workspace.dependencies]`, `Cargo.lock` committed, CI uses `--locked`.
- `deny.toml`: licences allow-list (no GPL, AGPL, LGPL), `[[bans.deny]]` with `wrappers` encoding the rules of `design/11` §2 for the crates that exist so far (for example `gix` only wrapped by `codebase-vcs`).
- `xtask` is a binary crate with `cargo xtask check` (fmt, clippy, tests, deny) and `cargo xtask lint-selftest`, which proves each ban fires on a failing fixture crate (as Fonderie does).
- The binary prints its version and exits; real commands come with the missions that need them.
- CI: GitHub Actions on Blacksmith runners `blacksmith-4vcpu-ubuntu-2404`, `blacksmith-6vcpu-macos-15`, `blacksmith-4vcpu-windows-2025` (owner's instruction, 2026-11-23, replacing the GitHub-hosted labels); steps `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`.

## Out of scope

Any behaviour. Release engineering (DEC-0042). The engine crates.

## Context

`design/11-architecture-and-codebase.md` §1, §2, §5, §6, §7.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the workspace builds and is lint-clean | `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo nextest run --workspace --locked` exits 0 (a `cargo test` fallback is allowed only if nextest cannot be installed, and is noted in the Log) |
| J2 | licences and bans are enforced and proven | `cargo deny check` exits 0 and `cargo xtask lint-selftest` exits 0, where the selftest fails each ban on a fixture and passes on the clean tree |
| J3 | CI is green on the three OSes | the workflow `check` succeeds on the branch for ubuntu, macOS and Windows |

## Stop when

The pinned toolchain cannot be installed. A needed dependency has a GPL, AGPL or LGPL licence.

## Log

- 2026-11-23: toolchain 1.93.0 installed with rustup (`--profile minimal -c rustfmt -c clippy`). Tools installed with `cargo install --locked`: cargo-nextest 0.9.152, cargo-deny 0.22.0. clap pinned `=4.6.9`.
- J1 passed locally: `cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo nextest run --workspace --locked` exits 0 (nextest, no fallback).
- J2 passed locally: `cargo deny check` and `cargo xtask lint-selftest` exit 0. The selftest covers the 11 workspace lints and the bans (gix, minijinja, the internal crate directions, GPL, AGPL, LGPL), each with a failing fixture and a passing one.
- J3 is UNVERIFIED: `.github/workflows/ci.yml` (job `check`, matrix ubuntu-24.04, macos-15, windows-2025) is written and its YAML parses, but it has not run on GitHub. The mission stays `running` until the branch is green on the three systems.
- Deviations from `touches`: `.cargo/config.toml` (the `cargo xtask` alias) and the checks `crates/codebase/tests/version.rs`, `xtask/tests/j2.rs` are the only additions outside the list. The J2 test runs the two J2 commands from nextest.
- No ban can forbid a dependency on the binary `codebase` (a ban also matches the workspace root); the wrapper lists of the other crates never name a user of `codebase`. Banning `codebase-vcs` and the like beyond `codebase` is enforced; `codebase-starlark` and the other crates of design/11 get their bans with their own missions.
- The `clippy.toml` `disallowed-types` / `disallowed-methods` of design/11 section 2 are not set: the crates they protect (engine, tools, sandbox) do not exist yet.
- 2026-11-23, owner instruction: CI runs on Blacksmith. The runner labels were changed (contract and workflow) from `ubuntu-24.04`, `macos-15`, `windows-2025` to the Blacksmith labels above, taken from docs.blacksmith.sh. Windows runners are in public beta there. The Blacksmith GitHub App must be installed on the repository for jobs to start.
- 2026-11-23: the first CI run failed on all runners: `cargo install cargo-deny --version 0.22.0` needs rustc 1.95 while the workspace is pinned to 1.93.0. CI now installs cargo-deny 0.21.0 (supports rustc 1.89); `cargo deny check` and `cargo xtask lint-selftest` pass locally with it (the tool version recorded above as 0.22.0 is superseded).
- 2026-11-23: J3 verified. CI run 45158274886 on commit 360b5d8 (Blacksmith runners): `check` succeeded on `blacksmith-4vcpu-ubuntu-2404`, `blacksmith-6vcpu-macos-15` and `blacksmith-4vcpu-windows-2025`. All three milestones pass; the mission is done.
