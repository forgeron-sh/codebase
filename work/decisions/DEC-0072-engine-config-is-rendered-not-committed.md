+++
id = "DEC-0072"
title = "The settings of a capability live in the contract and are rendered to the engine at run time; a native escape hatch stays"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0015", "design/19"]
+++

## Context

The owner wants no tool config file in the repository (no hook-manager file, no static-analysis config). A common vocabulary cannot express everything a tool can do.

## Choice

1. Common settings are written in the contract per capability, in the capability's vocabulary. The adapter renders them to the engine's own config under `.codebase/engines/<engine>/<digest>/`, git-ignored and content-addressed, and passes it by flag or environment variable. The digest is part of the cache key.
2. `native = {...}` (inline) and `native_file = "path"` pass the engine's own syntax through untouched and are part of the key. They are allowed and visible: `codebase explain engine` lists the translated and the native settings, the engine, its version and the command.
3. Where a tool or an editor integration insists on a file at a fixed place, the compatibility mode generates it under `.codebase/compat/`; a generated file at the root is the last resort and is marked as generated.
4. Changing the engine of `format` is done by `codebase engine switch`, which reformats in one commit and records it in `.git-blame-ignore-revs`; it refuses on a dirty tree.

## Consequences

A repository that needs many native settings gains little from swapping engines; the design says so. Revisit if the native escape hatch is the majority use.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.
