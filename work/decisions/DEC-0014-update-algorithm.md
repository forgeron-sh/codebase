+++
id = "DEC-0014"
title = "Update algorithm"
kind = "architecture"
status = "accepted"
supersedes = []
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

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §5. Accepted 2026-11-23 so that INI-0001 can start; the owner may reopen it.
