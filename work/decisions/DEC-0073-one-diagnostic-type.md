+++
id = "DEC-0073"
title = "Every engine reports through one diagnostic type, `codebase-diagnostic/1`, the finding of `check` extended with a range and edits"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0015", "DEC-0039", "DEC-0009", "design/19"]
amended_by = ["DEC-0084"]
+++

## Context

Rules, delegates and (soon) engines each report differently, and the existing `Finding` has a line but no range and no edits. Three new consumers need ranges and exact edits: `codebase fix`, MCP and an editor surface.

## Choice

1. One diagnostic type, a superset of `Finding`: capability, engine and version, the engine's rule id and a normalised id where the adapter knows one, severity, path and range, message and fix text in Codebase's form (DEC-0039) with the engine's wording kept as detail, optional edits, optional docs link. `Finding` is its projection (`to_finding`); `codebase-findings/1` and the existing reports do not change until a mission extends them, with their goldens kept byte for byte.
2. Parsers are built in and tested on fixtures: SARIF, a declarative `json-path` mapping, `regex`, unified diff, JUnit and a few named parsers. The existing outputs (terminal, `--report-md`, GitHub annotations and checks, SARIF, JSON, JUnit) are produced from it unchanged for existing findings.
3. Normalised rule ids are a convenience, never a promise. The engine is shown only when asked.

## Consequences

The new type lives in a pure crate (`codebase-diagnostic`, MIS-0092); every golden of existing findings stays byte for byte. Revisit if the normalised ids mislead.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.
