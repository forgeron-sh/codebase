+++
id = "DEC-0018"
title = "Toolchain ownership"
kind = "architecture"
status = "proposed"
supersedes = []
affects = []
+++

## Question

Toolchain ownership

## Options

own all; delegate all; own simple + delegate Rust/Go/Python

## Recommendation

**own Node/Bun/Deno/binaries; rustup, GOTOOLCHAIN, uv delegated** [X20][X21][X18]

## Reversibility and revisit

Reversibility: M. Revisit when: rustup stagnates; signed Rust downloads required [X22].

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 05 §2. Proposed. Not settled: it waits for the initiative that needs it; do not build on it as if it were.
