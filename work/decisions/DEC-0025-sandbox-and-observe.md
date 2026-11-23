+++
id = "DEC-0025"
title = "Sandbox and observe"
kind = "architecture"
status = "proposed"
supersedes = []
affects = []
+++

## Question

Sandbox and observe

## Options

none; full; Linux Landlock + observe (ptrace) + write-diff everywhere

## Recommendation

**Linux Landlock opt-in; observe mode in scheduled CI; none on macOS/Windows** [X40][X41][X43]

## Reversibility and revisit

Reversibility: H. Revisit when: seccomp-unotify ready; demand on macOS.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 07 §2–3. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.
