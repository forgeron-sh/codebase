+++
id = "MIS-0100"
title = "The settings of a capability are rendered into the engine's own config under `.codebase/engines/`, keyed, and shown by `codebase explain engine`, with rustfmt as the first renderer"
status = "running"
delivery = "DLV-0015"
decided = ["DEC-0072", "DEC-0071", "DEC-0060", "DEC-0085"]
closes = []
context = ["design/19-capabilities-and-engines.md", "docs/capabilities.md", "docs/cache.md", "docs/cli.md", "docs/run.md", "work/missions/MIS-0098-an-engine-runs/mission.md", "work/missions/MIS-0098-an-engine-runs/report.md", "crates/codebase/src/run/engine.rs", "crates/codebase/src/capabilities.rs", "crates/codebase/src/explain.rs", "crates/codebase-cache/src/key/", "layers/rust/engines/rustfmt.toml"]
touches = ["crates/codebase/src/", "crates/codebase/tests/", "crates/codebase-plan/src/", "crates/codebase-cache/src/key/", "crates/codebase-cache/tests/", "crates/codebase-contract/src/", "schema/", "layers/base/", "layers/rust/", "codebase.toml", "codebase.lock", "rustfmt.toml", ".gitignore", "examples/", "docs/capabilities.md", "docs/cache.md", "docs/cli.md", "work/missions/MIS-0100-engine-config-rendered/"]
mode = "afk"
review = ["fs", "concurrency", "contract"]
depends_on = ["MIS-0098"]
budget = 240
+++

## Why

DLV-0015's exit criterion 4 asks that a capability's settings render to the engine's own config under `.codebase/engines/`. The rendered config must be part of the cache key, and the native escape hatch must be visible in `codebase explain engine`. MIS-0098 made an engine run, but it refuses `{config}` (CBK-0663) and passes no setting to the tool. So a repository still needs a `rustfmt.toml`, and changing that file never invalidates a `format` task: it is not an input of the task. This mission removes both limits and gives MIS-0101 (TypeScript) and the clippy and nextest engines a renderer to build on.

## Goal

Take a project that requires a capability whose engine names a renderer (`[config] render`). For it, `codebase run` writes the engine's own config under `.codebase/engines/<engine>/<digest>/`. That config holds the translated `settings`, then `native`, then `native_file`. The task's command gets its path through `{config}`. The engine component of the task's key holds the digest of the rendered bytes.

`codebase explain engine <capability> [<project>...] [--format text|json]` prints, for each project:
- the engine and the pin of its tool;
- the command, with `{config}` filled in;
- each translated setting with the engine key it became;
- the native settings and the `native_file`;
- the rendered path and its digest;
- a tool config file that the rendered config makes the tool ignore.

The first renderer is `rustfmt-toml`. It renders the format settings of DEC-0085 §1 (L2) that Rust has:
- `line_width` becomes `max_width`;
- `indent = { style, width }` becomes `hard_tabs` and `tab_spaces`;
- `line_endings` becomes `newline_style`.

This repository moves its `rustfmt.toml` into `[capabilities.format] settings` and deletes the file.

## Out of scope

- Engines other than rustfmt. clippy, cargo-nextest and the rust layer's `requires_capabilities` of `lint` and `test` are a later mission of DLV-0015. TypeScript renderers belong to MIS-0101.
- The `lint` vocabulary (`level`, `rules`).
- Rule maps and `duty switch` (DLV-0020).
- `fix` mode, `codebase fix` and `engine switch` (MIS-0102).
- The compatibility mode under `.codebase/compat/` and editor setup (DLV-0016).
- Renaming capability and engine to duty and adapter, and moving engine files to `adapters/` (DLV-0018, DEC-0082, DEC-0083). This mission keeps today's words and places.
- `clippy.toml`, which stays.
- A check rule that reports a stray tool config file. `explain engine` shows it; a rule, if wanted, is a ticket in triage.
- Cleaning old digests out of `.codebase/engines/`.

## Acceptance

- [ ] **K1, rendering at task creation.** `cargo nextest run -p codebase --test engine_config` passes on a fixture repository with:
  - a crate whose `[capabilities.format]` says `settings = { line_width = 80, indent = { style = "space", width = 2 } }`. Its rendered file under `.codebase/engines/rustfmt/<digest>/rustfmt.toml` holds `max_width = 80` and `tab_spaces = 2`, and `codebase run format` reports a line longer than 80 that the default width (100) would accept;
  - a crate with `native = { use_small_heuristics = "Max" }`, carried into the file untouched;
  - a crate with `native_file` inside the repository, merged;
  - one setting outside the vocabulary of `format`: CBK-0665, naming the closest known setting;
  - one setting the renderer cannot translate (`quotes`): CBK-0666, naming the renderer and the settings it translates;
  - one key set by two sources (a setting and `native`): CBK-0667, naming both sources;
  - a `native_file` missing, unreadable, not in the renderer's syntax, or outside the repository (`..`, an absolute path, a link that leaves the root): CBK-0668;
  - a `{config}` in the template of an engine with no `[config] render`, still CBK-0663.

  Every error is found when the task is made, before anything runs. The codes are CBK-0665 to CBK-0668, inside the block CBK-0660 to CBK-0669 (check `rg CBK-066` before the push).
- [ ] **K2, the key.** `cargo nextest run -p codebase-cache -p codebase --test engine_key` passes:
  - the `engine` component holds the SHA-256 of the rendered bytes, and `explain hash` and `codebase-key/1` show it (schema and golden updated);
  - changing a setting, `native`, the bytes of `native_file`, or the renderer's output for the same settings changes the key;
  - a task whose engine has no renderer has the key it had before this mission (every existing key test passes unchanged).
- [ ] **K3, files and concurrency.**
  - `.codebase/engines/` is written only at the content-addressed path, by a write to a temporary file in the same directory followed by a rename. A file already there with the same digest is not rewritten.
  - Two `codebase run format` started at once on the same fixture both pass, and leave one file per digest and no temporary file (a test).
  - `git status` is clean after a run on this repository: `.codebase/engines/` is ignored by this repository's `.gitignore` and by the `.gitignore` of `layers/base/files/`.
- [ ] **K4, explain engine.** `cargo nextest run -p codebase --test explain_engine` passes on the K1 fixture:
  - the text output shows the items of the goal;
  - `--format json` is a new `codebase-explain-engine/1` with its schema in `schema/` and a golden;
  - a `rustfmt.toml` at the fixture's root is listed as ignored by the tool;
  - an unknown capability is CBK-0650, as today.
- [ ] **K5, dogfood and docs.**
  - With `rustfmt.toml` deleted and `[capabilities.format] settings = { line_width = 100 }` in `codebase.toml`, `codebase run format` passes on this repository and `codebase check --strict` exits 0.
  - `cargo xtask shop` leaves `examples/` committed. `codebase lock` is committed.
  - `layers/base` (the `.gitignore` line) and `layers/rust` (the renderer in `rustfmt.toml`) move by a minor version, each with its CHANGELOG. Tests that name these versions are updated and named in the report.
  - `docs/capabilities.md` (the vocabulary, renderers, CBK-0665 to CBK-0668, the new meaning of CBK-0663), `docs/cache.md` and `docs/cli.md` say what changed.

## Riskiest invariant

Any change to the bytes of a rendered config changes the task's key, and a task whose engine has no renderer keeps exactly the key it had.

## Spikes

S1, first, recorded in the report with the real commands and outputs, using the rustfmt pinned by `rust-toolchain.toml`. Run `cargo fmt --check -- --config-path <file> --color never` from a member crate of a scratch workspace, then check three things:
- (a) the file's `max_width` is honoured, even when a `rustfmt.toml` with another value sits at the workspace root;
- (b) the edition still comes from the package's `Cargo.toml`;
- (c) the flag works on the stable channel.

If (a) fails, try the environment or the other flags that rustfmt documents. Stop as described below if none works.

## Stop when

Done: K1 to K5 hold, the report is written with S1, the checks that passed and the tests changed after their commit, and the status is `review`.

Stop early, with `problem` and what was tried, when:
- S1 finds no way on stable to make `cargo fmt` read a config file chosen by Codebase in place of the one it finds in the tree;
- adding the digest changes the key of a task whose engine has no renderer;
- a golden of `tests/golden/` or `examples/` changes for any reason other than the new `.gitignore` line, the layers' versions and the lock;
- something in this repository other than the `fmt` task's `inputs` reads `rustfmt.toml`, so that deleting it changes a verdict;
- the budget is spent.
