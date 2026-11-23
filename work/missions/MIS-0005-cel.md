+++
id = "MIS-0005"
title = "Level-2 rules: CEL expressions"
initiative = "INI-0001"
status = "running"
depends_on = ["MIS-0003"]
decided = ["DEC-0009", "DEC-0010"]
touches = ["crates/codebase-rules/", "tests/fixtures/rules/", "deny.toml", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

A rule can be an expression over the workspace model, with a documented API (`api = 1`), evaluated with bounded time and no I/O.

## Why

Level 1 covers most rules. A short expression covers the next ones ("an app never depends on another app unless tagged") without a scripting language.

## Constraints

- The API a rule sees is the one of `design/03` §4.1: projects, kinds, tags, edges, file existence and file contents through `FileSource`. Nothing else.
- Evaluation cannot loop, allocate without bound or touch I/O; an expression that errors is a finding at the rule's severity with the error position, not a crash.
- The expression language is versioned (`api = 1`) so a later version does not change old rules.

## Spikes

- **TC-01 L2 language.** Baseline: level 1 only. Candidate: the `cel` crate (and `cel-interpreter` if that is the maintained one). Task: write ten hard project-level rules in CEL: the project-level rules of the worked examples in `design/02` §4 and §5, plus those of the shop contract of MIS-0008. Pass: at least 9 of 10 expressible, evaluation of 1,000 rules over 100 projects under 50 ms, licence permissive, no unsafe needed in our code, error positions available. If CEL fails, evaluate regorus once; if that fails too, stop (DEC-0010 is revisited, level 2 is dropped from v0).

## Out of scope

Level 3 (Starlark), WASM plugins.

## Context

`design/03` §3.3, §4, §4.1; DEC-0010.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the spike is run and recorded | the Log holds the table of the ten rules and the measured times; DEC-0010 is updated to `accepted` with the exact crate version or marked `withdrawn` |
| J2 | expressions evaluate over the model with errors reported as findings | `cargo nextest run -p codebase-rules --test cel`: the ten rules, an infinite-loop attempt, an expression with a type error, a rule using an API field that does not exist (error names the field) |
| J3 | self-tests cover L2 rules like L1 rules | `cargo run -p codebase -- rules test tests/fixtures/rules/` exits 0 with L2 fixtures included |

## Stop when

The spike fails.

## Log

(empty)
