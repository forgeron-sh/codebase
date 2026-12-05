# Writing a mission contract, and the lint before `ready`

A contract is `work/missions/MIS-nnnn-<slug>.md` (`work/README.md`, "Missions"). It is set `ready` only when every line of the lint below holds (DEC-0065). The one who writes it runs the lint; a coder who finds a line false stops at once (`blocked`) instead of working around it.

## Template

```text
+++
id = "MIS-nnnn"
title = "<what is true when it is done>"
initiative = "INI-nnnn"
status = "draft"
depends_on = []
decided = []
touches = []
risk = "T1"
needs_owner = []
+++

## Objective
## Why
## Constraints
## Out of scope
## Context
## Spikes
## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |

## Stop when
## Log
```

## The lint

1. **Touches complete.** For each milestone, list the files it will change and check each is under a `touches` path. The usual misses: the root `codebase.lock` whenever `layers/` changes; `examples/` whenever `layers/` or `shapes/` change; the JSON schema and `tests/expect/` goldens of every report or output the mission extends; `Cargo.lock` when a crate's dependencies change; `docs/` pages the change makes stale; `work/notebook/` and `work/runs/MIS-nnnn/`.
2. **Commands exist.** Every command, flag, test binary and file a check names exists today, or a milestone of this mission creates it (`cargo xtask --help`, `codebase <cmd> --help`, `ls`).
3. **Checks run before merge.** Every check can run on the mission's branch: no check that needs a tag, a release, a workflow on the default branch or a schedule. Those are written as post-merge steps, named in the Log, and the thread does them after the merge.
4. **Owner inputs settled.** `needs_owner` is empty, or the mission is not `ready`. A `proposed` decision the mission needs is either accepted by its scope (`work/README.md`) or the mission is not `ready`.
5. **One session.** The mission fits one coder session: at most about four milestones, one crate family, one kind of change. A larger one is cut into missions with `depends_on`.
6. **Decisions agree.** Nothing in the contract contradicts an accepted decision; `decided` lists the ones it builds on.
7. **Stop when is real.** Each `Stop when` line names a condition the coder can observe, and what to record.
