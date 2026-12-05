+++
id = "DEC-0027"
title = "Who writes the shared cache"
kind = "architecture"
status = "accepted"
supersedes = []
affects = []
+++

## Question

Who writes the shared cache

## Options

everyone; CI; trusted refs server-enforced

## Recommendation

**trusted refs from OIDC claims, PR namespaces, release builds bypass cache** [N8][X56]

## Reversibility and revisit

Reversibility: M. Revisit when: not stated.

## Source

Proposed by the design study (`design/14-decisions-log.md`); detail in 07 §4.

Accepted by the owner (2026-12-05, on the card of the MIS-0070 thread), for the client side only, recommendation unchanged: only trusted refs write the shared cache. Built in MIS-0070: a run writes when `[remote] write = "trusted"` and its ref (`GITHUB_REF` outside a pull request event, else the branch of `HEAD`) is in `trusted_refs`. It keeps an honest run from writing; the barrier is the credential given to the workflow (read-only for pull requests, read-write for the trusted one). The server half (OIDC claims, a namespace for each pull request, release builds that bypass the cache) is not built and will be decided on its own when the server of `design/08` section 3.1 is started.
