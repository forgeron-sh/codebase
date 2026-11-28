+++
id = "DEC-0023"
title = "Store and resource scope"
kind = "architecture"
status = "accepted"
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

Accepted on 2026-11-28 by the owner's standing delegation ("take the right decisions, go on alone"), for INI-0003 (`design/12` §3.4): the recommendation is unchanged: the machine-wide resource broker (a small file per slot, OS advisory locks, no daemon) is built in INI-0003; the machine-wide content-addressed store belongs to INI-0004 and is not started by this acceptance.
