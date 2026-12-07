+++
id = "DEC-0071"
title = "A repository states the capabilities its projects must have; interchangeable engines provide them"
kind = "product"
status = "accepted"
supersedes = []
affects = ["INI-0015", "DEC-0012", "DEC-0033", "design/19"]
amended_by = ["DEC-0082", "DEC-0083", "DEC-0091"]
+++

## Context

Hygiene tools (formatters, linters, secret scanners, static analysers) are wired one at a time: a delegate rule here, a task there, a config file and a CI job each. The owner asked on 2026-12-05 for every project to be required to have the standard capabilities, with the tool behind each one installed, run and reported by Codebase, and replaceable.

## Choice

1. A **capability** is a named duty with a scope, modes and a speed class, defined as data in a layer. A kind of project requires capabilities (`requires_capabilities`); the base-layer rule `capability-missing` reports a project that lacks one, as a content-level rule that runs in `check` without any engine installed. It is a warning until a date, then an error, with waivers that expire (DEC-0017).
2. An **engine** is a pinned tool manifest (DEC-0019) plus an adapter, as data: command templates per mode, file selection, output parser, config renderer, speed class, certified version range. No adapter code in v1; a WASM adapter waits for INI-0008.
3. The engine of a capability is chosen by the project, its kind, the repository or the layers, or is `recommended`, a default that a layer release can change.
4. A capability run is a task instance of the workflow graph, cached by DEC-0060 with the engine, its version and the rendered config digest in the key.
5. Hook steps, secret scanning (DEC-0069) and dependency checks (DEC-0070) are capabilities. Those three decisions are amended to say so and stay `proposed`.

## Consequences

Delegate rules (DEC-0012, DEC-0033) become the first engines; their findings must not change. Every engine enters through a mission that reads its primary sources and certifies its adapter on fixtures. Revisit if two engines of one capability cannot share a diagnostic type without losing what users need.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.
