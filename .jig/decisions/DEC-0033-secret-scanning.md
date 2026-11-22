+++
id = "DEC-0033"
title = "Secret scanning"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Secret scanning

## Options

build; delegate gitleaks; trufflehog

## Recommendation

**delegate to gitleaks (MIT); not trufflehog (AGPL) in defaults** [X69]

## Reversibility and revisit

Reversibility: H. Revisit when: gitleaks unmaintained.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 07 §7. Awaiting a human's decision.
