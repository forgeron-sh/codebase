+++
id = "DEC-0007"
title = "Duplicate or read native manifests?"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Duplicate or read native manifests?

## Options

a. declare everything; b. read manifests, declare only what they cannot state

## Recommendation

**b**: avoids turbo's manual sync problem [T14]; model built from git index + manifests, no resolver

## Reversibility and revisit

Reversibility: L. Revisit when: a manifest family proves unparseable.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 02 §1, 03 §2. Awaiting a human's decision.
