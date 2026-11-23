+++
id = "DEC-0013"
title = "Template engine"
kind = "tech"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Template engine

## Options

MiniJinja, Tera 2, handlebars, own

## Recommendation

**MiniJinja** (`cargo:minijinja`), deterministic + golden corpus; confirmed by the spike TC-03 at the start of MIS-0006

## Reversibility and revisit

Reversibility: M. Revisit when: the TC-03 spike fails; maintainer risk.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 04 §2. Accepted 2026-11-23 so that INI-0001 can start; the owner may reopen it.
