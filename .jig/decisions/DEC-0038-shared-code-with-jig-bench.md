+++
id = "DEC-0038"
title = "Shared code with Jig/Bench"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Shared code with Jig/Bench

## Options

none; publish pure model crates + `workspace --json`

## Recommendation

**publish `codebase-contract`/`codebase-model`; JSON as the stable interface**

## Reversibility and revisit

Reversibility: M. Revisit when: Jig prefers its own manifest reader.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 16 §4. Awaiting a human's decision.
