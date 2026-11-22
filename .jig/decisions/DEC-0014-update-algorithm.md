+++
id = "DEC-0014"
title = "Update algorithm"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Update algorithm

## Options

a. 2-way overwrite; b. Copier-style regenerate + 3-way, per-file ownership, recorded hashes

## Recommendation

**b** [X57]

## Reversibility and revisit

Reversibility: L. Revisit when: merge success < 80 % in fleet updates.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §5. Awaiting a human's decision.
