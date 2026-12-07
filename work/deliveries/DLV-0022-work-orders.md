+++
id = "DLV-0022"
title = "Work orders: every finding carries a brief and its proof, and `codebase brief` hands them to agents"
status = "planned"
goal = "Every finding and every migration task in `--json` output carries a brief (what, where, why, files an agent may edit, the proof), and `codebase brief` writes the open ones as files an orchestrator can hand out."
origin = "human"
initiative = ""
plan = "DEC-0090"
appetite = "1 week"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

## Exit criteria

- [ ] `codebase-diagnostic` gains a `brief` field holding what, where, why, the files an agent may edit and the proof to run; `fix_text` becomes part of it, with the old field kept for one minor release (DEC-0090 §2).
- [ ] Every finding of `codebase check --json` has a brief whose proof, run after the fix, passes; tested on the shop example with one defect per family in use.
- [ ] `codebase brief` writes one file per open work order under a folder given on the command line; `--json` prints them; migration tasks of DLV-0021 appear once it is done.
- [ ] `design/19` §9 no longer lists an MCP surface; `docs/` say the CLI with `--json` is the agent interface (DEC-0090 §3).

## Risks

The JSON of findings becomes an interface agents depend on: version it in the schema. A vague brief makes agents produce changes that pass a weak proof (DEC-0090 risk).

## Out of scope

`codebase brief --fleet` (DLV-0009), any MCP server (DEC-0090 §3), any call to a model (DEC-0044).
