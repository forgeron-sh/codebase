+++
id = "DEC-0019"
title = "Tool manifests and lock"
kind = "architecture"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Tool manifests and lock

## Options

own; aqua runtime; proto plugins

## Recommendation

**own format close to proto v2 + aqua importer; lock per platform with sha256/provenance** [X7][X9][X11]

## Reversibility and revisit

Reversibility: M. Revisit when: the TC-09 spike shows maintenance burden.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 05 §3, §5. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.

Accepted on 2026-11-26 by the owner's standing delegation ("take the right decisions, go on alone"), for INI-0003 (`design/12` §3.3): the recommendation is unchanged. A real tool manifest is written only from primary sources, never from memory.
