+++
id = "DEC-0003"
title = "Execution is embedded in Codebase; moon and proto are migrated from, not wrapped"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["DEC-0002", "DEC-0006"]
+++

## Choice and reasons

The owners want as few outside tools as possible. The target is an engine inside Codebase: toolchains described as data, a task graph, a content-addressed cache, a remote cache speaking REAPI v2. Until it is trustworthy, repositories that need a cache keep their current tool; Codebase imports their configuration (`codebase import moon`, DEC-0006) and does not run them behind an adapter. A full remote-execution engine and a macOS sandbox are out of scope.

## Consequences

Repositories only speak `codebase.toml`. Cache correctness (false hits, undeclared inputs, environment leakage) is the main long-term cost and gets its own test strategy before any cache ships. The research recommends delegating first and revisiting under named conditions; this decision overrides it as the direction, not as the first step.
