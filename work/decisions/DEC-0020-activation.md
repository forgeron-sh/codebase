+++
id = "DEC-0020"
title = "Activation"
kind = "architecture"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Activation

## Options

shims; PATH hook; exec

## Recommendation

**exec/run first, shell hook, shims opt-in; native .exe launcher on Windows** [X28][X29]

## Reversibility and revisit

Reversibility: H. Revisit when: IDE users complain.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 05 §6. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.

Accepted on 2026-11-28 by the owner's standing delegation ("take the right decisions, go on alone"), for INI-0003 (`design/12` §3.3): the recommendation is unchanged. Only `codebase exec` is built in INI-0003 (MIS-0023); the shell hook and the shims stay for a later mission and are not started by this acceptance.
