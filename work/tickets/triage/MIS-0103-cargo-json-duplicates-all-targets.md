+++
id = ""
type = "DBT"
title = "The cargo-json parser reports a diagnostic twice under --all-targets; the clippy engine dedupes in awk"
status = "triage"
priority = "low"
source = "MIS-0103"
closed_by = ""
+++

## What

`cargo clippy --message-format=json --all-targets` prints a warning of the code of a library once for the library and once for its tests (and the same for a binary). The messages differ only by their `target`, so the parser `cargo-json` returns two identical diagnostics for one warning. MIS-0103 could not change `crates/` (MIS-0101 owns `codebase-diagnostic` in parallel), so `layers/rust/engines/clippy.toml` keeps the first of the messages that are equal from `"message":` on, with `awk`, and carries the exit status of clippy through descriptor 3.

The parser should drop a diagnostic equal to an earlier one (same path, range, rule and message), and the `run` of the engine could then lose the `awk` pipeline.

## Where

`crates/codebase-diagnostic/src/cargo_json.rs`; `layers/rust/engines/clippy.toml` (`[lint.check] run`).
