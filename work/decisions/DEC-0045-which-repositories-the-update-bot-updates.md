+++
id = "DEC-0045"
title = "Which repositories the update bot updates"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["DEC-0029", "DEC-0036"]
+++

## Question

How does the update bot know which repositories to update?

## Options

a. a GitHub custom property on each repository; b. a list in the policy repo; c. both

## Recommendation

**a**: the custom property `codebase` (`enrolled` or `paused`) defines the fleet. The bot updates enrolled repositories that have a `codebase.lock` on the default branch and are behind the target for at least one layer. The operator can narrow a run (`--repos`, `--exclude`, `--layer`, `--dry-run`), never widen it.

## Reversibility and revisit

Reversibility: M. Revisit when: custom properties are unavailable for a target customer, or a second forge is added.

## Source

Asked by the owner; detail in `design/09-service-and-fleet.md` §5.1. Accepted 2026-11-23 so that INI-0001 can start; the owner may reopen it.
