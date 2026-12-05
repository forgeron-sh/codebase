+++
id = "INI-0016"
title = "Editors and agents: the diagnostics of the engines reach MCP clients, editors and language servers through Codebase"
justified_by = ["DEC-0074", "DEC-0034", "DEC-0073"]
status = "planned"
+++

## Outcome

An agent asks Codebase for the diagnostics, explanations and fixes of a path over MCP. An editor user runs `codebase editor setup <editor>` and the editor's own extensions read the pinned binaries and rendered configs from `.codebase/`. Whether a `codebase lsp` proxy is built is decided by a measured spike. The design is `design/19` section 9.

## Entry criteria

INI-0015 done through MIS-0080 (engines and the diagnostic type exist). DEC-0074 accepted by the owner.

## Exit criteria

1. An MCP server (`codebase mcp`, read-mostly, DEC-0034) answers `diagnostics`, `explain`, `fix` (edits returned, not applied) and `run` for a capability, with the same JSON as the CLI (first mission).
2. `codebase editor setup` for two editors makes the engines reachable at `.codebase/bin/`, renders compat configs under `.codebase/compat/` and writes only user-level or git-ignored settings, on the three systems (second mission).
3. A spike records the latency of an LSP proxy on a real repository for two engines and says go or no go (third mission). A go creates a further mission.

## Effort

About 3 to 4 weeks (estimate) for the first two; the LSP proxy, if built, is a further 4 to 6.

## Missions (proposed)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0085 | `codebase mcp` | MIS-0080 | T1 |
| MIS-0086 | `codebase editor setup`, stable binary paths, compat configs | MIS-0080 | T1 |
| MIS-0087 | LSP proxy spike with a latency budget and a go or no go | MIS-0086 | T0 |

## Out of scope

Language intelligence (completion, definitions, rename), a hosted service, writing to an editor's shared settings files without the user's say.

## Log

- 2026-12-05, design thread: created as `planned` with `design/19` section 9.
