+++
id = "DEC-0074"
title = "Editors and agents reach the engines through Codebase: CLI and MCP first, a compatibility mode second, an LSP proxy only on a measured spike"
kind = "product"
status = "accepted"
supersedes = []
affects = ["INI-0016", "DEC-0034", "design/19"]
+++

## Context

The owner expects most work to go through AI, with a compatibility mode for the editor holdouts, and would like Codebase to proxy language servers if that is feasible. General-purpose servers that wrap linters (efm-langserver and kin) and LSP multiplexers exist, so the idea is feasible; its cost and latency are not known.

## Choice

1. Order: the CLI with `--json` and the hooks (they exist), then MCP (DEC-0034, read-mostly, edits returned, never applied by the server), then `codebase editor setup` (stable binary paths under `.codebase/bin/` into the machine-wide store, compat configs under `.codebase/compat/`, only user-level or git-ignored editor settings), then an LSP proxy.
2. The LSP proxy relays the servers of engines that have one, publishes the normalised diagnostics of command-line engines run on the buffer, and routes formatting and code actions. It does not provide language intelligence (completion, definitions, rename), which stays with the editor's own servers.
3. The proxy is built only if a spike (MIS-0087) measures acceptable latency on a real repository for two engines.

## Consequences

This accepts that an editor in compatibility mode runs the tool outside the cache. DEC-0034 stays `proposed` until INI-0016 starts, and this decision builds on it only through that initiative. Revisit when the spike result is in.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.
