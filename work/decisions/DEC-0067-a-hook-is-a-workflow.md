+++
id = "DEC-0067"
title = "A git hook is a workflow with a hook context; hooks are feedback, CI is the gate"
kind = "product"
status = "accepted"
supersedes = []
affects = ["INI-0013", "design/02", "design/17"]
+++

## Context

`design/02` section 3.11 sketched `[hooks]` as lists of command lines. Since then workflows became graphs (DEC-0056 to DEC-0059) and the cache is on by default (DEC-0066). Git cannot make a client hook mandatory (`--no-verify`, a fresh clone, an agent sandbox).

## Choice

1. `[hooks.<event>]` has the `steps` of a workflow (strings and tables, `needs`, `matrix`, `when`), run by the same scheduler, cache and report. The context adds `hook` and `staged` to the CEL names of DEC-0058. It replaces the command-list sketch, which no code reads.
2. A step is a reference to a task or workflow of the contract, never a new command. A rule reports a hook step that the `[ci] required_check` workflow does not reach.
3. Hooks are advisory: enforcement is the required check in CI, which also runs the hook steps over the range of a pull request. A bypass (`--no-verify`, `CODEBASE_SKIP`) is allowed, and the second is logged.
4. File-wise steps run on a snapshot of the index; whole-project steps run on the working tree and say when it differs from the index. The working tree is never stashed or rewritten.

## Consequences

`design/02` section 3.11 is amended when the first mission merges. A step with a staged variant is part of the task format (DEC-0008). Revisit when the snapshot cost on large repositories exceeds the budget of `design/17` section 10.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.

Amended 2026-12-05 by DEC-0071: a step of a hook may be a capability (`{ capability = "format", scope = "staged" }`), which an engine provides; `capabilities = "fast"` runs every required capability of class `fast`. The rest is unchanged.
