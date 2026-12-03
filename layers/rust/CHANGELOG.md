# Changelog of the layer rust

## 1.2.0

- The tasks `fmt`, `clippy` and `test` read the package name with `cargo metadata --no-deps` (the package whose manifest is the crate's `Cargo.toml`) instead of a pattern: a single-quoted `name = 'x'` and a `[lib] name` written before `[package]` now work. A script stops with a message when cargo cannot say which manifest the crate has. The lookup uses POSIX `awk` only (BSD awk on macOS). The way each script finds cargo is unchanged.
- `AGENTS.md` says to add a crate first: until a repository has one, `codebase run check` stops on CBK-0522.
- No migration. A `[tasks.fmt]` (or other table) of your own that `codebase update` kept is not changed: it is recorded as yours in `.codebase/answers.toml` and stays kept.

## 1.1.0

- `codebase.toml` gets `[ecosystems.cargo]` (`projects = "members"`, `exact_versions = "all"`): every crate is a project of `codebase workspace`.
- The tasks `fmt` (check only), `clippy` (`-D warnings`) and `test`, declared once for the kind `crate`, and `deny` for the repository, which skips with a line when cargo-deny is not installed. Each script finds cargo itself: the strict PATH of `codebase run` holds none.
- The workflow `check`: `codebase:check`, `fmt`, `clippy`, `test`.
- `codebase update` adds them to an existing repository; a table you already wrote under one of these keys (your own `[tasks.fmt]`) is kept as it is. No migration.

## 1.0.0

First release.
