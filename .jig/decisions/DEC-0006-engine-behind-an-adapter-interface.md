+++
id = "DEC-0006"
title = "Engine behind an adapter interface?"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = ["DEC-0003"]
+++

## Question

Engine behind an adapter interface?

## Options

a. trait with moon + native; b. one engine, `import`/`export moon`

## Recommendation

**b**: one-use abstraction (Fonderie rule 9 [I2]); moon barely used in Forgeron [I1]

## Reversibility and revisit

Reversibility: H. Revisit when: a paying moon user refusing to migrate.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in supersedes part of DEC-0003; 06 §1. Awaiting a human's decision.
