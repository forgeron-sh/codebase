+++
id = "DEC-0012"
title = "Parse source for import graphs?"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = []
+++

## Question

Parse source for import graphs?

## Options

a. tree-sitter now; b. delegate and certify, revisit on demand

## Recommendation

**b**: Forgeron's import rules are folder-level, need module resolution [I1]

## Reversibility and revisit

Reversibility: H. Revisit when: 3 repos need "neutral entry" rules; a language without a tool.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 03 §5. Awaiting a human's decision.
