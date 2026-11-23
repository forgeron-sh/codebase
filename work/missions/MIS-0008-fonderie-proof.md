+++
id = "MIS-0008"
title = "Proof on Fonderie and Forgeron"
initiative = "INI-0001"
status = "draft"
depends_on = ["MIS-0004", "MIS-0007"]
decided = ["DEC-0002", "DEC-0012"]
touches = ["tests/corpus/", "tests/expect/", "docs/"]
risk = "T0"
needs_owner = ["read access to Fonderie and Forgeron, pinned commits, and the findings their own scripts report"]
+++

## Objective

Show on copies of Fonderie (Rust only) and Forgeron (mixed TypeScript and Rust) that `codebase check` reproduces what their own scripts enforce today, with the same contract format and a different layer, and that `codebase new` output passes its own check.

## Why

This is the exit criterion of INI-0001 (`design/12` §3). If the group's own repositories do not pass, the contract is wrong and the roadmap stops there (kill criterion, `design/12` §6).

## Constraints

- Read-only on copies: nothing is committed to Forgeron or Fonderie from this repository. Their changes are their own missions (`design/12` §5).
- The corpus is pinned by commit and fetched by `cargo xtask corpus`, never vendored.
- Findings are compared to the expected set captured from the repositories' own scripts at the same commit. Differences are classified: a missing rule (fix here), a legitimate extra finding (explain in the Log), or a script bug (report to the owner).
- Import rules that dependency-cruiser enforces in Forgeron are reproduced through the delegate rule, not reimplemented (DEC-0012).

## Out of scope

Replacing any script in Forgeron or Fonderie. Python and Go repositories.

## Context

`design/12` §3, §5; `design/02` §4, §5; `design/03` §5.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | Fonderie passes with the `rust` layer | `cargo nextest run -p codebase --test fonderie_parity` against `tests/expect/fonderie/` |
| J2 | Forgeron findings equal the expected set | `cargo nextest run -p codebase --test forgeron_parity` (shared with MIS-0003 J2 and MIS-0004 J3) |
| J3 | the initiative's exit criteria are checked one by one | the Log lists INI-0001's four exit criteria with the evidence for each; the owner reads it |

## Stop when

The corpus is not available. Parity needs a rule the design rejected (a tree-sitter import graph, DEC-0012): record it and ask.

## Log

(empty)
