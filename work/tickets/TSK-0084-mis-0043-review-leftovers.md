+++
id = "TSK-0084"
title = "leftovers of the MIS-0043 review"
status = "triage"
priority = ""
source = "NB-0084 (archive/notebook/NB-0084-mis-0043-review-leftovers.md)"
closed_by = ""
+++

- Fragile package name: `layers/rust/files/codebase.toml.j2` reads the name with `sed` (double quotes only, first `name` line). `name = 'x'` and a `[lib] name` before `[package]` break a crate's tasks. Use `cargo metadata --no-deps --format-version 1` or `cargo pkgid` (MIS-0047).
- `$CARGO_HOME/bin/cargo` is trusted first and the cargo binary is not part of the task key. Before the remote cache (INI-0006), add the toolchain identity (`cargo --version`, `rustc -vV`) to the key or mark these tasks not shareable. A CI that restores `~/.cargo` from a cache a pull request can write is the case to avoid.
- `crates/codebase-template/src/patch.rs:396`: `owner_tables` applies to every patched key, not only to a key the old version did not patch.
- Two layers that deep-patch the same task give a task with both `run` and `script`: `new` exits 0, the next `check` fails with CBK-0114. The render could refuse it.
- `codebase update` writes merged files before `.codebase/update/state.json`: an interrupted run (EPIPE) leaves a half-updated tree with no `--abort`. Older than MIS-0043.
- `rust_layer_tasks` tests return Ok when cargo or cargo-deny is missing, so they show PASS instead of SKIP. A CI image without rustup would make checks 1 and 2 pass vacuously.
- The root `Cargo.lock` is outside the `touches` of a layer mission that adds a dev dependency; the report must also name the version-string updates of existing tests.
- A fresh `rust-workspace` fails `run check` with CBK-0522 until a crate exists (O2); the untracked root `Cargo.lock` makes `--affected` select every crate until committed.
