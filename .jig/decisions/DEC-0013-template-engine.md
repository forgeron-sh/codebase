+++
id = "DEC-0013"
title = "Template engine"
kind = "tech"
supersedes = []
enforced_by = []
advisory = true
affects = []
covers = ["cargo:minijinja"]
evidence = []
+++

## Question

Template engine

## Options

MiniJinja, Tera 2, handlebars, own

## Recommendation

**MiniJinja** (`cargo:minijinja`), deterministic + golden corpus; bench:NED-0006

## Reversibility and revisit

Reversibility: M. Revisit when: bench:NED-0006; maintainer risk.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §2. Awaiting a human's decision.
