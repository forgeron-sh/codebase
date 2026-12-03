+++
id = "MIS-0049"
title = "The rust tasks put the directory of the cargo they found on the PATH, so a plain toolchain (Homebrew) finds rustc, cargo-fmt and cargo-clippy"
initiative = "INI-0011"
status = "review"
depends_on = ["MIS-0047"]
decided = ["DEC-0030"]
touches = ["layers/rust/", "examples/", "tests/", "crates/codebase/tests/", "codebase.lock", "docs/", "work/notebook/"]
risk = "T1"
needs_owner = []
+++

## Objective

In each of the `fmt`, `clippy`, `test` and `deny` scripts of `layers/rust/files/codebase.toml.j2`, once cargo (or cargo-deny) is found in a directory `$dir`, run `PATH="$dir:$PATH"; export PATH` before running it, for every one of the four places the scripts search. The PATH of a task is already strict (`/usr/bin:/bin`), so this adds only the toolchain's own directory.

## Why

Found by the owner on macOS with a Homebrew cargo (`/opt/homebrew/bin`, a plain toolchain, no rustup proxies). In a repository made by `codebase new --shape rust-workspace` plus `codebase add crate core3`, `codebase run check` fails all three tasks of the crate:

- `fmt`: `error: no such command: fmt`;
- `clippy`: `error: no such command: clippy`;
- `test`: `could not execute process rustc -vV`.

The scripts find `/opt/homebrew/bin/cargo`, but run it under the strict PATH of `codebase run`, where it cannot find `rustc`, `cargo-fmt` or `cargo-clippy`, which sit next to it. On Linux, rustup's proxies hide this.

## Constraints

- Tests first, committed, failing on the code before the change. The test is a hermetic copy of the Homebrew shape:
  - `CARGO_HOME` is a temporary directory whose `bin` is a symbolic link to the `bin` of the real toolchain sysroot (`rustc --print sysroot`);
  - `HOME` is a directory with no `.cargo`;
  - PATH is `/usr/bin:/bin`.

  The test expects `ok` for fmt, clippy and test of one crate, and a broken format fails only `fmt`. When the sysroot has no `cargo-fmt` or `cargo-clippy`, it skips with a `skipped:` line.
- The rust layer stays 1.2.0 (not released); its CHANGELOG entry says it. Re-pin `codebase.lock` with `codebase lock`, and regenerate `examples/` with `cargo xtask shop`.
- MIS-0048 runs at the same time and also regenerates `examples/` and `codebase.lock`. Keep that diff minimal; the orchestrator regenerates on merge.

## Acceptance checks

1. The Homebrew-shaped run of `codebase run check` gives `ok` for fmt, clippy and test of the crate.
2. Broken formatting fails only that crate's `fmt`.
3. The existing `rust_layer_tasks` checks still pass (rustup's cargo, no cargo, no cargo-deny).

## Out of scope

Windows tasks; the cargo binary as an input of the task key (NB-0084).

## Log

- 2026-12-03 created by the coder at the orchestrator's request, from the owner's report on macOS.
- 2026-12-03 coder: test committed and failing on the old scripts, fix done, status `review`. Report given to the orchestrator (the harness refused the file).
