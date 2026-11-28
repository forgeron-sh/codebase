+++
id = "DEC-0021"
title = "Daemon"
kind = "architecture"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Daemon

## Options

yes; no + stat cache

## Recommendation

**no daemon**

## Reversibility and revisit

Reversibility: H. Revisit when: warm no-op > 1 s at 2k projects.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 06 §12. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.

Accepted on 2026-11-28 by the owner's standing delegation ("take the right decisions, go on alone"), for INI-0003 (`design/12` §3.4): the recommendation is unchanged: no daemon in v1; the revisit trigger stands (a warm no-op above 1 s at 2 000 projects).
