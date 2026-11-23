+++
id = "MIS-0001"
title = "The contract: schema, parsing, errors, JSON Schema"
initiative = "INI-0001"
status = "running"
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

(empty)
