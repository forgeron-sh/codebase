+++
id = "DEC-0003"
title = "Execution is embedded in Hallmark; moon and proto are a migration adapter only"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = ["DEC-0002"]
+++

## Choice and reasons

The owners want as few outside tools as possible. The target is an engine inside Hallmark: toolchains described as data, a task graph, a content-addressed cache, a remote cache speaking REAPI v2. Until it is trustworthy, an adapter generates moon and proto configuration from the contract. A full remote-execution engine and a macOS sandbox are out of scope.

## Consequences

Repositories only speak `hallmark.toml`. Cache correctness (false hits, undeclared inputs, environment leakage) is the main long-term cost and gets its own test strategy before any cache ships. The research recommends delegating first and revisiting under named conditions; this decision overrides it as the direction, not as the first step.
