+++
id = "DEC-0037"
title = "Shared files with Jig"
kind = "architecture"
status = "withdrawn"
supersedes = []
affects = []
+++

## Question

Shared files with Jig

## Options

Codebase owns AGENTS.md; Jig owns it; regions

## Recommendation

**marked regions; Jig's `brief` region is foreign to Codebase** [I3]

## Reversibility and revisit

Reversibility: H. Revisit when: not stated.

## Why withdrawn

Jig is no longer a dependency of this repository (2026-11-23). The marked-region technique stays in `design/04` §4 as a general rule for any tool that shares a file.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §4, 16. Withdrawn 2026-11-23: see the note above.
