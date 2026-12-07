+++
id = "DEC-0044"
title = "Agent handoff for conflicted updates"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["DEC-0014", "DEC-0034"]
amended_by = ["DEC-0089"]
+++

## Question

How does a conflicted `update` get finished by an AI agent?

## Options

a. none, humans only; b. a generated guide and state files that an agent follows, verified by Codebase; c. Codebase calls a model itself

## Recommendation

**b**: `codebase update --handoff` writes `.codebase/update/GUIDE.md` and `state.json`; the agent edits files with its own tools; `--continue` re-runs `check`, refuses leftover markers and out-of-scope edits. Codebase never calls a model.

## Reversibility and revisit

Reversibility: H. Revisit when: agents resolve conflicts wrongly often enough to matter.

## Source

Requested by the owner; detail in `design/04-scaffold-and-update.md` §5.6 and `design/10-developer-experience.md` §8. Accepted 2026-11-23 so that INI-0001 can start; the owner may reopen it.
