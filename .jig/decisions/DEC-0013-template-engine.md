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

**MiniJinja** (`cargo:minijinja`), deterministic + golden corpus; BN-03

## Reversibility and revisit

Reversibility: M. Revisit when: BN-03; maintainer risk.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §2. Awaiting a human's decision.
