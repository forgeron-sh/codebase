+++
id = "MIS-nnnn"
title = "A behaviour, in a few words"
status = "draft"            # draft | ready | running | review | human | done | problem | abandoned
delivery = "DLV-nnnn"
decided = []                # accepted decisions this mission applies
closes = []                 # tickets it closes, e.g. ["DEF-0004"]
context = []                # what to read before starting, besides the decisions
touches = []                # indicative: files and folders expected to change
# Nanofactory extensions, not in the Minifactory model:
mode = "afk"                # afk | hitl
review = []                 # triggers: fs, secrets, input, concurrency, contract, data
depends_on = []             # missions that must be done first
budget = 120                # minutes of agent time; past it, stop and set "problem"
+++

## Why

How this mission serves the delivery, in two or three sentences.

## Goal

The behaviour that will exist when the mission is done.

## Out of scope

What a reasonable agent might do here and must not.

## Acceptance

- [ ] A check that is a command or an observation, runnable today.

## Riskiest invariant

Only when `review` is not empty: the one property that must hold, in one sentence.

## Human decision

Only in `hitl` mode: the decision a person must take, and what the agent does before it.

## Stop when

What done looks like, and what makes the agent stop early (the budget always does).
