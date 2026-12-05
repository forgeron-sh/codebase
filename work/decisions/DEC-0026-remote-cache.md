+++
id = "DEC-0026"
title = "Remote cache"
kind = "architecture"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Remote cache

## Options

own protocol; turbo HTTP; REAPI subset

## Recommendation

**REAPI v2 cache subset; recommend bazel-remote; own server later as OIDC-aware front** [X45][X46]

## Reversibility and revisit

Reversibility: M. Revisit when: not stated.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 08 §2–3. Accepted by MIS-0069 (2026-12-05, as `work/README.md` allows a mission to do): the recommendation is unchanged (REAPI v2 cache subset, bazel-remote as the server to test against) and the spike S1 passed: `tonic` 0.14.9 builds in the workspace with no `protoc` and no build script, `cargo deny check` is clean, and a hand-written client talks to a hand-written server. The server of our own and the OIDC front stay later (DEC-0027 is still proposed).
