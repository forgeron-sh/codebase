---
name: nf-run
description: Carry out a mission end to end and close it (Nanofactory method). Use when the owner says to run, do, take or finish a mission (MIS-nnnn), or to continue the work, in a repository that has work/ and .nanofactory/.
---

# Run a mission

Read `.nanofactory/METHOD.md` and `.nanofactory/checklist.md` first if they are not in context.

## Start

1. Read `mission.md`, then the decisions in `decided`, then what the contract points to. Nothing else is required reading.
2. Check that the mission is `ready` and its `depends_on` are `done`. Otherwise stop and say why.
3. Set `status = "running"`, and the tickets of `closes` `in_progress`. One branch, one pull request for the mission.

## Work

- Tests first where there is behaviour: a commit of tests, then a commit of code.
- Run the repository's check locally before each push.
- `touches` is indicative: edit what the mission needs, and note each deviation for the report.
- Stop and ask on the cases of `METHOD.md` section 6 only (`status = "human"`). For the rest, decide and note it.
- A non-blocking finding becomes a ticket in `triage` in `work/tickets.md`, and you go on.

## Review, only if `review` is not empty

Set `status = "review"` and follow `.nanofactory/review.md`: start a fresh sub-agent or ask the owner for a fresh session, with the contract and the diff. One round of fixes at most. Still not valid: `status = "problem"`, and the owner decides.

## Close

1. Write `report.md` from `.nanofactory/templates/report.md`.
2. Go through checklist B line by line.
3. Set `status = "done"`, the tickets of `closes` `done`, add the mission's line to `work/log.md`, tick the mission in its delivery.
4. These tracking changes go in the same pull request as the code.
5. Push, open the pull request: what was verified, what was not. CI is the gate.

Tell the owner in a few lines: done or not, what was checked, what remains.
