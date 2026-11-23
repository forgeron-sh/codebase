+++
id = "DEC-0038"
title = "Shared code with Jig/Bench"
kind = "architecture"
status = "withdrawn"
supersedes = []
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

## Why withdrawn

Jig and Bench are no longer dependencies (2026-11-23). `codebase-contract` and `codebase-model` stay pure crates, but publishing them is decided later.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 16 §4. Withdrawn 2026-11-23: see the note above.
