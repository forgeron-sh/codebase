# Changelog of the layer rust

## 1.1.0

- `codebase.toml` gets `[ecosystems.cargo]` (`projects = "members"`, `exact_versions = "all"`): every crate is a project of `codebase workspace`.
- The tasks `fmt` (check only), `clippy` (`-D warnings`) and `test`, declared once for the kind `crate`, and `deny` for the repository, which skips with a line when cargo-deny is not installed. Each script finds cargo itself: the strict PATH of `codebase run` holds none.
- The workflow `check`: `codebase:check`, `fmt`, `clippy`, `test`.
- `codebase update` adds them to an existing repository; a table you already wrote under one of these keys (your own `[tasks.fmt]`) is kept as it is. No migration.

## 1.0.0

First release.
