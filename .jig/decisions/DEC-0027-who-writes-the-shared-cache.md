+++
id = "DEC-0027"
title = "Who writes the shared cache"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Who writes the shared cache

## Options

everyone; CI; trusted refs server-enforced

## Recommendation

**trusted refs from OIDC claims, PR namespaces, release builds bypass cache** [N8][X56]

## Reversibility and revisit

Reversibility: M. Revisit when: not stated.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 07 §4. Awaiting a human's decision.
