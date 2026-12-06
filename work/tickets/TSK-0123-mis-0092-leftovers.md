+++
id = "TSK-0123"
title = "MIS-0092 leftovers: what the diagnostic parsers do not read, and what the caller must supply"
status = "triage"
priority = ""
source = "NB-0123 (archive/notebook/NB-0123-mis-0092-leftovers.md)"
closed_by = ""
+++

From the coder's report (`work/runs/MIS-0092/report.md`); the review has not run yet, the reviewer adds its own candidates.

- **N1 (decide before MIS-0098).** A SARIF result with no file is an error, because a `Diagnostic` has a mandatory `path` and `range`. `codebase check --format sarif` writes such results for findings with no path (a repository-level rule), so its own report cannot always be read back. If the runner must read it, `Diagnostic.path` becomes optional (a schema change, DEC-0073) or the parser skips and counts them. Today a result with a file and no region is at 1:1.
- **N2.** Columns are converted only when the caller gives a `LineSource` (`parse_with_lines`, `parse_counted`). Without it a UTF-16 or byte column is kept as is, exact for ASCII lines. The runner (MIS-0098) must pass the lines of the files it checked for ESLint, which counts in UTF-16 code units, and for SARIF runs without `columnKind`.
- **N3.** The `json-path` parser gives no `edits`: the fixes of ESLint (`fix.range`) and the spans of oxlint (`span.offset`) are character or byte offsets, which need the file to become lines and columns. An engine that wants its autofix through `codebase fix` has to be read with SARIF, cargo JSON or a diff, or run in fix mode.
- **N4.** `Diagnostic.normalized_rule` is never set by a parser; it is the adapter's (MIS-0093, MIS-0098).
- **N5.** The goldens were derived from the fixtures by a script written independently of the parsers, then read by hand; a new tool version means a new capture and a new golden, not a regenerated one.
- **N6.** `cargo deny` is not installed in the coder's environment: the `deny.toml` wrappers of `codebase-contract` and `codebase-model` now list `codebase-diagnostic`, and `nightly.yml` is the first run of that check. `jsonschema` is a dev-dependency of the crate (the schema test), already in the lock.
- **N7.** The fixture crate `tests/fixtures/diagnostic-rust` has its own `[workspace]` table and no lock file, and its `src/fmt.rs` is unformatted on purpose: do not run `cargo fmt` or `cargo clippy` in it, and do not add it to the workspace.
