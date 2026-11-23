+++
id = "DEC-0007"
title = "Duplicate or read native manifests?"
kind = "architecture"
status = "accepted"
supersedes = []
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

Proposed by the design study (`design/14-decisions-log.md`); detail in 02 §1, 03 §2. Accepted 2026-11-23 so that INI-0001 can start; the owner may reopen it.
