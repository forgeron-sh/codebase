+++
id = "DEC-0056"
title = "Workflows as a graph (INI-0012) come before the local cache, which keys the steps of that graph; MIS-0045 stays in INI-0011"
kind = "process"
status = "accepted"
supersedes = []
affects = ["INI-0004", "INI-0011", "INI-0012", "MIS-0045"]
+++

## Context

INI-0011 (a new repository is usable) is closing: MIS-0043, MIS-0044 and MIS-0046 to MIS-0049 are done, MIS-0045 is `ready` with an owner input open (where the `codebase` binary is distributed from). The owner named the next phase on 2026-12-04, in this order: workflows as a graph (steps with `needs` between them, `matrix`, `when`, a report that looks like the checks of a GitHub pull request), then a refresh of INI-0004, the local cache behind a gate, with no remote cache (INI-0006 stays later).

Two questions of sequencing follow. Does the cache wait for the graph? And what happens to MIS-0045, whose generated `check.yml` is also the file that publishes the step report?

## Options

On the order:

a. The cache first, as `design/12` §1 orders the tiers, the graph after.
b. The graph first (INI-0012), then the cache, whose key identifies the task instances the graph makes (a matrix value is part of what a task is).
c. Both at once on separate branches.

On MIS-0045:

a. Absorb it into INI-0012, since the generated CI is where the step report is published.
b. Keep it in INI-0011, unchanged; INI-0012 does not depend on it, and dogfoods its report where the binary is built from the tree.
c. Keep it in INI-0011 and make INI-0012's CI mission depend on it.

## Choice

Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **Order b.** INI-0012 runs first, as MIS-0050 to MIS-0053. INI-0004's cache missions (MIS-0054 to MIS-0057) follow: MIS-0054 (the key) depends on MIS-0051 (matrix and `when`), because a matrix instance is a task of its own whose matrix values enter its key, and a step skipped by `when` is never keyed. MIS-0055 (the store) depends on MIS-0052 too, because a cached task is shown in the step report. Running both initiatives at once (c) would have two missions change `codebase-run` and `crates/codebase/src/run/` together; the flow-log shows that parallel missions on the same files cost a hand merge (MIS-0013).
2. **MIS-0045, option b.** It stays in INI-0011, untouched, `ready`, with its owner input. Absorbing it (a) or depending on it (c) would put an owner input that has nothing to do with the graph (where the binary is published) on INI-0012's path. INI-0012 proves the report on GitHub with Codebase's own CI, where the binary is built from the tree (MIS-0053); the generated `check.yml` gains the `codebase run check` step and the report flags, and leaves the install step to MIS-0045.
3. Both MIS-0045 and MIS-0053 change `layers/base/files/.github/workflows/check.yml.j2`. Neither rewrites the other's lines: MIS-0045 adds the install step before the `codebase` steps, MIS-0053 adds a step after `codebase check --strict`. Whichever merges second rebases onto the first and regenerates the examples (`cargo xtask shop`); MIS-0053's contract says so.

## Consequences

- `work/initiatives/INI-0012-workflows-as-a-graph.md` is created (status `proposed`), and INI-0004 is refreshed: its entry criterion for the opt-in cache is MIS-0051 done, not the corpus (DEC-0064).
- `design/12` gets a short section that points to both initiatives and their order.
- No mission of INI-0004 changes the workflow syntax; a cache mission that needs to is stopped and the change goes through a decision.

## Revisit

When the owner settles MIS-0045's input before MIS-0053 starts: MIS-0053 then also checks the generated `check.yml` on a real runner with the installed binary.
