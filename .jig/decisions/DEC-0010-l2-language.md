+++
id = "DEC-0010"
title = "L2 language"
kind = "tech"
supersedes = []
enforced_by = []
advisory = true
affects = []
covers = ["cargo:cel"]
evidence = []
+++

## Question

L2 language

## Options

CEL, Starlark-only, regorus, none

## Recommendation

**CEL** (`covers = ["cargo:cel"]`), evidence pending bench:NED-0004; hypothesis ring trial

## Reversibility and revisit

Reversibility: H. Revisit when: bench:NED-0004 verdict.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 03 §4. Awaiting a human's decision.
