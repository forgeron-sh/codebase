+++
id = "DEC-0021"
title = "Daemon"
kind = "architecture"
status = "proposed"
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
