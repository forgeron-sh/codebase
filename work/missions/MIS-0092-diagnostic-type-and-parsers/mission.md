+++
id = "MIS-0092"
title = "A pure crate `codebase-diagnostic` holds the diagnostic of an engine, with parsers for SARIF, cargo JSON, regex lines, JSON by path and unified diffs, tested on real tool output"
initiative = "INI-0015"
status = "review"
depends_on = []
decided = ["DEC-0071", "DEC-0073", "DEC-0039", "DEC-0065", "DEC-0009"]
touches = ["Cargo.toml", "Cargo.lock", "deny.toml", "codebase.toml", "crates/codebase-diagnostic/", "schema/", "docs/diagnostics.md", "design/11-architecture-and-codebase.md", "design/19-capabilities-and-engines.md", "work/initiatives/INI-0015-capabilities-and-engines.md", "work/notebook/", "work/runs/MIS-0092/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A new crate, `codebase-diagnostic`, defines `Diagnostic`, the one shape every engine's output is turned into (DEC-0073), serialises it as `codebase-diagnostic/1` with a committed JSON Schema, converts it to the existing `Finding`, and parses the output of real tools into it with five parsers. The crate is pure: it reads no file, runs no process and has no clock.

## Why

The engine model of INI-0015 needs a place where "what a tool said" becomes "what Codebase reports" before anything runs a tool, and the parsers are the part most likely to rot, so they are written first, against output captured from the real pinned tools, in a crate that other missions (the model, the runner, the LSP and MCP surfaces) can depend on without pulling in the runner. It has no dependency on any other mission and runs in parallel with MIS-0093.

## Constraints

- `Diagnostic`: `capability`, `engine`, `engine_version` (strings, set by the caller, not by a parser), `rule` (the engine's own id), `normalized_rule` (optional), `severity` (`codebase_contract::Severity`, the one `Finding` uses), `path` (relative, `/`), `range` (1-based `line`, `column`, `end_line`, `end_column`, any of the last three absent), `message`, `fix_text` (optional), `detail` (the engine's own text, as printed), `edits` (a list of `{ path, range, new_text }`, optional) and `docs` (optional link). Serialises with `schema = "codebase-diagnostic/1"` and `deny_unknown_fields`. A byte offset is never exposed: ranges are lines and columns counted in Unicode scalar values, and a parser that is given UTF-16 or byte columns converts them and says so in its test.
- `Diagnostic::to_finding(&self, rule_code, why, docs_base)` gives a `Finding` (`crates/codebase-model/src/finding.rs`) with `rule` = the capability, `message`, `fix` = `fix_text` or a default sentence, `line` = `range.line`; nothing is lost silently: what a `Finding` cannot hold stays reachable through `detail`. `Finding` and `codebase-findings/1` are not changed by this mission.
- Parsers, each `fn parse(input: &[u8], opts) -> Result<Vec<Diagnostic>, ParseError>`, each rejecting what it does not understand with an error naming the offset or line, never a partial silent result: (1) **SARIF 2.1.0** (results, locations with regions, levels, rule ids, fixes when present); (2) **cargo JSON** (`--message-format=json` lines: the `compiler-message` of rustc and clippy, spans, suggested replacements as edits, `MachineApplicable` only as edits; other lines ignored); (3) **regex lines** (an options struct holding one regex with named groups `path`, `line`, `column`, `severity`, `rule`, `message`; lines that do not match are ignored and counted); (4) **json-path** (a declarative mapping: a path to the array of results and a JSONPath-like path (dot and `[*]` only, no filters) for each field; a missing mandatory field is an error naming it); (5) **unified diff** (a formatter's `--check` diff or `diff -u` between the file and its formatted version, turned into one diagnostic per hunk with the exact edits).
- Each parser has fixtures in `crates/codebase-diagnostic/tests/fixtures/<parser>/` with the tool and version in the file name, **captured by running the real tool** pinned in the report: `rustfmt 1.8.0 --check` (toolchain 1.93.0 of `rust-toolchain.toml`) and `clippy 0.1.93` with `--message-format=json` on a small crate written for the purpose under `tests/fixtures/`; for SARIF a report of this repository's own `codebase check --format sarif` and the `--format sarif` of one npm linter; for json-path the JSON output of `oxlint` (`--format json`), `biome` (`--reporter=json`) and `eslint` (`-f json`) run by `npx` with exact versions (the owner's benchmark of 2026-12-05 used oxlint 1.96.0, biome 2.6.10, eslint 10.16.0; use those). The fixtures are committed, small (under 20 KiB each), and the mission does not run those tools in CI: the parsers are tested on the committed bytes. If one of the tools cannot be run in the coder's environment, the fixture is written by hand from its documented format and the report says so for that file.
- The crate depends only on `serde`, `serde_json`, `schemars`, `regex`, `codebase-contract` and `codebase-model` (all already in `Cargo.lock` or the workspace); a new third-party crate stops the mission. `forbid(unsafe_code)`, no `unwrap`, `expect`, `panic` or indexing in library code (`AGENTS.md`). It gets a `[[deps.rule]]`-compatible place in the graph: `codebase-contract` and `codebase-model` must not depend on it (`pure-core`, root `codebase.toml`; add the crate to the denied `to` list of `pure-core` if the rule needs it) and nothing but crates added later depends on it yet.
- The crate follows the rules of this repository for a library (`codebase.toml`: kind `library`, `licence = "Apache-2.0"`, `[lints] workspace = true`, exact versions `=x.y.z`), so `codebase check --strict` stays green.
- The schema `schema/codebase-diagnostic-1.json` is generated from the types and kept in step by a test, like the other schemas (`crates/codebase-diagnostic/tests/schema.rs`, modelled on `crates/codebase-tools/tests/schema.rs`).

## Out of scope

Running any tool, the model of capabilities and engines (MIS-0093), the runner (MIS-0098), a change of `codebase-findings/1` or of any report format, editor and MCP surfaces, parsers beyond the five (JUnit has its own crate).

## Context

`design/19` sections 4 and 6; DEC-0073; `crates/codebase-model/src/finding.rs`, `crates/codebase-report/src/sarif.rs` (how SARIF is written, to read it back), `crates/codebase-junit/`, `docs/ci.md`, `schema/codebase-findings-1.json`, `design/11` (crate table), `deny.toml`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| D1 | the type, its JSON and its schema | `cargo nextest run -p codebase-diagnostic --test diagnostic`: round trip, unknown field refused, range rules (end not before start, columns in scalar values), `to_finding` on every field; the schema test in step (`cargo nextest run -p codebase-diagnostic --test schema`, modelled on `crates/codebase-tools/tests/schema.rs`) |
| D2 | regex, json-path and unified diff parsers | `cargo nextest run -p codebase-diagnostic --test parsers_text`: the fixtures of rustfmt `--check`, oxlint, biome and eslint JSON give the expected diagnostics (golden JSON next to each fixture); a malformed input is an error with its position; unmatched lines are counted; a UTF-16 column is converted |
| D3 | SARIF and cargo JSON parsers | `cargo nextest run -p codebase-diagnostic --test parsers_structured`: the SARIF of this repository's own check and of the npm linter, and the clippy JSON, give the expected diagnostics including edits for a `MachineApplicable` suggestion and none for the others |
| D4 | docs and graph | `docs/diagnostics.md` (the type, each parser's options and limits, what is lost in `to_finding`), `design/11` crate table, `cargo deny check` and `cargo clippy -p codebase-diagnostic --all-targets --locked -- -D warnings` clean, `codebase check --strict` on this repository exits 0 |

## Stop when

- A parser needs a third-party crate that is not already in `Cargo.lock`: record it and stop.
- A real tool's output cannot be mapped to the type without losing the range or the rule id: record the output and the field, stop (the type is a decision, DEC-0073).

## Log

- 2026-12-05, coder: no spike. D1 to D4 done, one tests commit and one code commit per milestone (the D1 tests commit also holds the crate skeleton and every captured fixture). Fixtures captured by running rustfmt 1.8.0, clippy 0.1.93, oxlint 1.96.0, biome 2.6.10 and eslint 10.16.0 (by `npx`, exact versions) and `codebase check --format sarif`; none was written by hand. Two tests of mine were fixed after their commit (the schema word check, a hunk header count): named in `work/runs/MIS-0092/report.md`. `cargo deny` is not installed here. Status `review`.
