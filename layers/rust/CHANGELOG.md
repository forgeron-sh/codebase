# Changelog of the layer rust

## 1.5.0

- The engine `rustfmt` renders the settings of `format` (MIS-0100): it names the renderer `rustfmt-toml` (`[config] render`) and runs `cargo fmt --check -- --config-path "{config}" --color never`. `codebase run` writes a `rustfmt.toml` under `.codebase/engines/rustfmt/<digest>/` from `[capabilities.format] settings` (`line_width` becomes `max_width`, `indent` becomes `hard_tabs` and `tab_spaces`, `line_endings` becomes `newline_style`), then `native`, then `native_file`, and rustfmt reads that file in place of any `rustfmt.toml` of the tree. The digest of the file is part of the key of the task. A repository whose `format` task ran with its own `rustfmt.toml` must move its settings into `[capabilities.format]` (or `native_file`): the file is no longer read by this task, and `codebase explain engine format` lists it as ignored. The edition still comes from `Cargo.toml`.
- The task `fmt` of the kind `crate` is not changed: it still reads `rustfmt.toml` from the tree.
- No migration. `codebase update` from 1.4.0 changes the engine file.

## 1.4.0

- The engine `rustfmt` (`engines/rustfmt.toml`) provides the capability `format` of `base` 1.6.0: `cargo fmt --check` in the directory of the project, which checks that package only and writes nothing; its output (a unified diff) is read into one diagnostic per hunk. The layer sets it as the engine of `format` (a fragment of the layer), so a kind that requires `format` gets `<project>#format` as a task (`codebase run format`) and `codebase capabilities` says `rustfmt`.
- The layer requires `format` of no kind and the workflow `check` still runs the task `fmt`: replacing it comes with `codebase fix`.
- No migration. `codebase update` from 1.3.0 adds the engine file and the fragment.

## 1.3.0

- The workflow `check` is a graph (DEC-0057): `codebase:check`, `fmt`, `clippy` and `test` have no order between them and run together, and a gate `checks` (`targets = []`) needs the four, so it is the one step to require. Because the workflow now has a step written as a table, `codebase run check` reports it as checks: a line per step, `--report-md` and `--checks github` (`docs/run.md`, `docs/ci.md`). A workflow of strings only is not reported as checks.
- `clippy` and `test` no longer declare `outputs = ["/target/**"]`: that directory is cargo's incremental state, shared by every crate, not the result of a task, and overlapping outputs would make the tasks uncacheable (DEC-0063).
- No migration. `codebase update` from 1.2.0 brings the new `steps` of `[workflows.check]` and removes `outputs` from the tables the layer generated. If you changed the `steps` of `[workflows.check]`, the update reports a conflict on the key `workflows.check.steps` (both sides changed it): your value stays in `codebase.toml`, and `codebase update --continue` keeps it; copy the gate into your `steps` if you want it. A `[tasks.clippy]` or `[tasks.test]` of your own, or an `outputs` you added to one, is kept as it is and the update lists it as `kept`.

## 1.2.0

- The tasks `fmt`, `clippy` and `test` read the package name with `cargo metadata --no-deps` (the package whose manifest is the crate's `Cargo.toml`) instead of a pattern: a single-quoted `name = 'x'` and a `[lib] name` written before `[package]` now work. A script stops with a message when cargo cannot say which manifest the crate has. The lookup uses POSIX `awk` only (BSD awk on macOS). The places each script searches for cargo are unchanged.
- Each script puts the directory where it found cargo (or cargo-deny) first on the PATH of the task, so a plain toolchain without rustup proxies (Homebrew's `/opt/homebrew/bin`) finds `rustc`, `cargo-fmt` and `cargo-clippy` next to cargo. Before, `fmt` and `clippy` failed with `no such command` and `test` with `could not execute process rustc -vV`.
- `AGENTS.md` says to add a crate first: until a repository has one, `codebase run check` stops on CBK-0522.
- No migration. A `[tasks.fmt]` (or other table) of your own that `codebase update` kept is not changed: it is recorded as yours in `.codebase/answers.toml` and stays kept.

## 1.1.0

- `codebase.toml` gets `[ecosystems.cargo]` (`projects = "members"`, `exact_versions = "all"`): every crate is a project of `codebase workspace`.
- The tasks `fmt` (check only), `clippy` (`-D warnings`) and `test`, declared once for the kind `crate`, and `deny` for the repository, which skips with a line when cargo-deny is not installed. Each script finds cargo itself: the strict PATH of `codebase run` holds none.
- The workflow `check`: `codebase:check`, `fmt`, `clippy`, `test`.
- `codebase update` adds them to an existing repository; a table you already wrote under one of these keys (your own `[tasks.fmt]`) is kept as it is. No migration.

## 1.0.0

First release.
