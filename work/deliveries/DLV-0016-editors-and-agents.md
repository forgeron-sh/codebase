+++
id = "DLV-0016"
title = "Editors: the diagnostics of the engines reach editors and language servers through Codebase"
justified_by = ["DEC-0074", "DEC-0073", "DEC-0090"]
status = "planned"
+++

## Outcome

An editor user runs `codebase editor setup <editor>` and the editor's own extensions read the pinned binaries and rendered configs from `.codebase/`. Whether a `codebase lsp` proxy is built is decided by a measured spike. The design is `design/19` section 9.

## Entry criteria

INI-0015 done through MIS-0098 (engines and the diagnostic type exist). DEC-0074 accepted by the owner.

## Exit criteria

1. `codebase editor setup` for two editors makes the engines reachable at `.codebase/bin/`, renders compat configs under `.codebase/compat/` and writes only user-level or git-ignored settings, on the three systems (first mission).
2. A spike records the latency of an LSP proxy on a real repository for two engines and says go or no go (second mission). A go creates a further mission.

## Effort

About 2 to 3 weeks (estimate) for the first; the LSP proxy, if built, is a further 4 to 6.

## Missions (proposed)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0108 | `codebase editor setup`, stable binary paths, compat configs | MIS-0098 | T1 |
| MIS-0109 | LSP proxy spike with a latency budget and a go or no go | MIS-0108 | T0 |

## Out of scope

Language intelligence (completion, definitions, rename), a hosted service, writing to an editor's shared settings files without the user's say.

## Log

- 2026-12-07, nf-plan: the MCP server is removed from the scope (DEC-0090, accepted: the CLI with `--json` is the agent interface; DEC-0034 superseded). Agents are served by DLV-0022.
- 2026-12-05, design thread: created as `planned` with `design/19` section 9.
