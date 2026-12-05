+++
id = "MIS-0001"
title = "The contract: schema, parsing, errors, JSON Schema"
initiative = "INI-0001"
status = "done"
depends_on = ["MIS-0000"]
decided = ["DEC-0002", "DEC-0007", "DEC-0008", "DEC-0016", "DEC-0017", "DEC-0039"]
touches = ["crates/codebase-contract/", "crates/codebase/", "schema/", "tests/fixtures/contract/", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase-contract` parses and validates a `codebase.toml` of schema 1 into typed values, with no I/O, and `codebase check --contract` reports a bad contract with the error standard of DEC-0039. The JSON Schema of the contract is generated and committed.

## Why

The contract is the one stable thing in Codebase (`design/02`). Every other crate reads it. Getting its shape, its errors and its versioning right first is what keeps later missions from changing it.

## Constraints

- Sections and semantics follow `design/02` §3 exactly: header (`schema`, `name`, `extends`, `shape`), `kinds`, `projects` overrides, edges and `deps.rule`, `licences`, `toolchain`, `env`, `tasks`, `ecosystems`, `rule`, `waiver`, `hooks`, `agents`, `ci`. Sections whose behaviour comes later (tasks, toolchain, env) are parsed and validated but not acted on.
- Inheritance and merge semantics of `design/02` §6 live here as pure functions over already-parsed contracts (`locked`, merge by `id`, `!x` removal), without resolving `extends` (that needs I/O and belongs to MIS-0006).
- Unknown keys are errors with a "did you mean" suggestion (edit distance) and the source line and column.
- `schema` is required and must be an integer this version knows; a newer one is a clear error (`design/02` §7).
- Errors carry a code, what, why, fix and location (DEC-0039, `design/10` §4). Codes use the prefix `CBK-`; the contract range is `CBK-01xx`.
- Waivers must have `rule`, `expires` and `owner`, and `expires` at most 90 days after the waiver's `created` date unless the rule's policy says otherwise (DEC-0017).
- The crate does no I/O, no clock, no environment access: it takes `&str`.
- JSON Schema is generated from the Rust types (spike TC for the generator: use `schemars` unless it cannot express the `deny_unknown_fields` and untagged cases, in which case write the schema generator by hand and say so in the Log). The schema is committed at `schema/codebase-1.json`; a test fails when the committed file differs from the generated one.

## Out of scope

Resolving `extends`. Evaluating rules. The model of the workspace.

## Context

`design/02-contract-codebase-toml.md` (all), `design/10` §4, `design/14` DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | valid contracts parse, invalid ones fail with the right code, message and position | `cargo nextest run -p codebase-contract --test parse` with fixtures under `tests/fixtures/contract/` (the two worked examples of `design/02` §4 and §5 adapted to `codebase`, one fixture per error code, unknown-key suggestions, wrong `schema`, expired and over-long waivers) |
| J2 | the JSON Schema is generated, committed and in sync | `cargo nextest run -p codebase-contract --test json_schema`, and `schema/codebase-1.json` validates both worked examples and rejects the invalid fixtures when checked with an independent validator in the test |
| J3 | the CLI reports contract errors | `cargo nextest run -p codebase --test contract_cli`: `codebase check --contract` exits 0 on a valid file, 2 on an invalid one, and prints the first line self-sufficient (code and what), per `design/10` §4 |

## Stop when

A needed field of the schema contradicts an accepted decision. The error standard cannot be met without I/O in the contract crate.

## Log

- 2026-11-23: generator spike (TC for the JSON Schema): `schemars` 1.2.3 expresses `deny_unknown_fields` (`additionalProperties: false`) and the untagged cases (`anyOf`), so the schema is generated, not written by hand. Two cases needed help: the required keys of a waiver (a `transform` on `Waiver`, because serde must accept a waiver without them to report CBK-0110 with a position) and `schema` (`range(min = 1, max = 1)`). `schema/codebase-1.json` is regenerated with `cargo run -p codebase-contract --example generate-schema > schema/codebase-1.json`.
- New dependencies, all exact: toml 1.2.2 (parse, serde, std; spans for positions), serde 1.0.229, serde_json 1.0.154, schemars 1.2.3, and for tests only jsonschema 0.63.1 (`default-features = false`, the independent validator of J2). `cargo deny check` and `cargo xtask lint-selftest` stay green; no change to `deny.toml` was needed.
- Error codes of the contract range: CBK-0100 file unreadable (reported by the CLI), 0101 TOML syntax, 0102 unknown key (did you mean, by edit distance), 0103 overlapping kinds (design/02 section 3.2), 0104 `schema` missing, 0105 `schema` not an integer, 0106 `schema` not supported (newer: upgrade), 0107 wrong type or missing key, 0108 invalid value (enum, duration, `extends` source, `.env` as an input), 0109 duplicate id, 0110 waiver incomplete, 0111 waiver expired, 0112 waiver too long, 0113 invalid date, 0114 exclusive keys (rule levels, `deny`/`allow_only`, `run`/`script`, `from`/`version`), 0115 toolchain version not exact; 0120 locked key changed and 0121 locked rule waived (both from `merge`). The docs link is `https://docs.codebase.invalid/e/CBK-nnnn`: a placeholder host, the product has no domain yet (design/10 section 4 writes `<domain>`); the owner sets it in `crates/codebase-contract/src/diagnostic.rs`.
- Interpretations where design/02 is silent, for the owner to confirm or change: (1) waivers: `created` is optional; the 90-day limit counts from `created`, or from today in `check` when it is absent (`parse` alone cannot know today and skips it); `expires` equal to today is not expired; the limit can be raised by `waiver_max_days` on the rule or in `[policy]` (DEC-0017 "unless the rule's policy says otherwise"); `reason` is optional. Dates are quoted strings, as in the design examples. (2) `locked`: design/02 section 6 shows `locked = true` on a rule; it is accepted on `[[rule]]` and `[[deps.rule]]`, and a top-level `locked = ["env.mode", "kinds.app.requires"]` (dotted key paths) locks scalars and plain arrays. (3) `merge(base, overlay)` works on the typed contracts through their TOML tables: same-id rules are replaced whole, plain arrays are concatenated without duplicates, `"!x"` removes `x`, restating a locked value unchanged is allowed. (4) Beyond the sections listed in the contract, `[policy]` and `[workflows]` are parsed because design/02 uses them. (5) `[ecosystems.<name>]` accepts cargo, npm, go, python. (6) `check` also needs no I/O: `codebase-contract` takes `&str` and a `Date`; the binary reads the file and the clock.
- CLI: `codebase check --contract [FILE]` (default `codebase.toml`) exits 0 and prints `FILE: contract ok (schema 1)`, or exits 2 and prints each diagnostic on stderr (`error[CBK-nnnn]: what`, then `-->` location, the source line, `= why`, `= fix`, `= docs`). An unreadable file is CBK-0100 with exit 2. Without arguments the binary still prints its version (MIS-0000 check).
- Milestones: J1 `cargo nextest run -p codebase-contract --test parse` (and `--test merge`) pass; J2 `cargo nextest run -p codebase-contract --test json_schema` passes; J3 `cargo nextest run -p codebase --test contract_cli` passes. The CI commands (fmt, clippy -D warnings, nextest --workspace --locked, cargo deny check, xtask lint-selftest) pass locally on Linux. The Windows and macOS runs are UNVERIFIED until CI runs on the branch; the tests avoid platform paths and the schema comparison normalises CRLF.
- 2026-11-23: CI on Windows failed `positions_do_not_depend_on_line_endings`: Git checked fixtures out with CRLF, and the test (which turns LF into CRLF) produced `\r\r\n`. Root cause is the checkout, not the contract code. Fixed with a root `.gitattributes` (`* text=auto eol=lf`), which also protects the byte-compared golden files and schemas of later missions. The frozen test is unchanged.
