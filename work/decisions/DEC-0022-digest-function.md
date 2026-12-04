+++
id = "DEC-0022"
title = "Digest function"
kind = "architecture"
status = "superseded"
supersedes = []
affects = []
+++

## Question

Digest function

## Options

BLAKE3; SHA-256

## Recommendation

**SHA-256** for keys and CAS (bazel-remote keys by SHA-256 [X46]); key schema versioned

## Reversibility and revisit

Reversibility: M. Revisit when: hashing > 10 % of no-op time; shared store with Lode.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 06 §4. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.
