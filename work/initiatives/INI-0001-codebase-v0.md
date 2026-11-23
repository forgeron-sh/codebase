+++
id = "INI-0001"
title = "Codebase v0: the contract, the check and the scaffold, proven on Forgeron and Fonderie"
status = "ready"
justified_by = ["DEC-0002"]
+++

## Outcome

`codebase check` runs on Forgeron and on Fonderie from a `codebase.toml` and reports what their own scripts report today (required files per kind, dependency rules, licences per folder, pinned versions, documented projects). `codebase new` and `codebase add` create a conformant repository from a base and language layers.

## Exit criteria

1. The `codebase.toml` schema is written, versioned and published as a JSON Schema.
2. Every rule Forgeron enforces by script (`templates:check`, import rules, licences) is reproduced by a rule with a failing and a passing fixture, or certified through a delegate rule (dependency-cruiser, cargo-deny) whose self-test passes.
3. `codebase new` produces a repository that passes its own `codebase check`.
4. Fonderie, a Rust-only workspace, passes with the same contract and a different layer.

## Missions

| Mission | Objective | Depends on |
| --- | --- | --- |
| MIS-0000 | Rust workspace, lints, CI, xtask | none |
| MIS-0001 | the contract: schema, parsing, errors, JSON Schema | MIS-0000 |
| MIS-0002 | the workspace model: git files, npm and Cargo readers | MIS-0001 |
| MIS-0003 | level-1 rules, waivers, exit codes | MIS-0002 |
| MIS-0004 | delegate rules, SARIF and JSON reports | MIS-0003 |
| MIS-0005 | level-2 rules (CEL), spike TC-01 | MIS-0003 |
| MIS-0006 | layers, templates, `new` and `add`, spikes TC-03 and TC-07 | MIS-0001, MIS-0002 |
| MIS-0007 | official layers `base`, `ts`, `rust`; Codebase certifies itself | MIS-0003, MIS-0006 |
| MIS-0008 | proof on Fonderie and Forgeron | MIS-0004, MIS-0007 |

Inputs only the owner can give are listed in each mission's `needs_owner`: pinned commits of Forgeron and Fonderie with the findings of their own scripts (MIS-0003 J2, MIS-0004 J3, MIS-0008), and the security contact and licence default for the `base` layer (MIS-0007).
