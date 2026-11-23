+++
id = "DEC-0023"
title = "Store and resource scope"
kind = "architecture"
status = "proposed"
supersedes = []
affects = []
+++

## Question

Store and resource scope

## Options

per repo; machine-wide

## Recommendation

**machine-wide CAS shared by worktrees + machine-wide resource broker** (replaces Forgeron's lock [I1])

## Reversibility and revisit

Reversibility: M. Revisit when: multi-user build hosts.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 06 §5, §10. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.
