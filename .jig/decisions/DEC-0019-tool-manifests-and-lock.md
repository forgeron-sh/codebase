+++
id = "DEC-0019"
title = "Tool manifests and lock"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Tool manifests and lock

## Options

own; aqua runtime; proto plugins

## Recommendation

**own format close to proto v2 + aqua importer; lock per platform with sha256/provenance** [X7][X9][X11]

## Reversibility and revisit

Reversibility: M. Revisit when: bench:NED-0012 shows maintenance burden.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 05 §3, §5. Awaiting a human's decision.
