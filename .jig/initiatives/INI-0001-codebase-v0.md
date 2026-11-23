+++
id = "INI-0001"
title = "Codebase v0: the contract, the check and the scaffold, proven on Forgeron and Fonderie"
justified_by = ["DEC-0002"]
+++

## Outcome

`codebase check` runs on Forgeron and on Fonderie from a `codebase.toml` and reports what their own scripts report today (required files per kind, dependency rules, licences per folder, pinned versions, documented projects). `codebase new` and `codebase add` create a conformant repository from a base and language layers.

## Exit criteria

1. The `codebase.toml` schema is written, versioned and published as a JSON Schema.
2. Every rule Forgeron enforces by script (`templates:check`, import rules, licences) has an equivalent rule, with a failing and a passing fixture.
3. `codebase new` produces a repository that passes its own `codebase check`.
4. Fonderie, a Rust-only workspace, passes with the same contract and a different layer.

## Missions

None yet. The design study in `design/` precedes the first mission; missions are written from it.
