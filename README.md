# Codebase

Codebase is the contract of a repository. As a hallmark certifies that a metal conforms, Codebase certifies repositories: it forms them, certifies that they stay conformant, updates them when the standard changes and, in time, runs their tasks.

## Status

The first initiative (INI-0001, v0) is done: the contract, `codebase check` with levels 1 and 2 (CEL) rules and delegate rules, `codebase new` and `codebase add` from the official layers `base`, `ts` and `rust`, and a built example, an online shop. Codebase certifies itself. The second (INI-0002) is done too: `codebase update` merges three-way per ownership mode and runs the layers' migrations, `codebase check-update` says whether an update is available, a conflicting update can be continued, aborted or handed to an AI agent with `--handoff`, and the shop example is updated from v1.0.0 to v2.0.0 in three scenarios. Fleet and task running are not written yet: the fleet is INI-0009. The organisation of the work is below.

- `work/` how work is done, decisions, initiatives, missions.
- `design/` the design study, starting at `design/00-index.md` (French summary at the top).
- `research/` the survey of existing tools.
