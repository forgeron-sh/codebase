---
name: nf-run
description: Carry out a mission end to end and close it (Nanofactory method). Use when the owner or an orchestrator says to run, do, take or finish a mission (MIS-nnnn), or to continue the work, in a repository that has work/ and .nanofactory/.
---

# Run a mission

Read `.nanofactory/METHOD.md` and `.nanofactory/checklist.md` first if they are not in context.

## Claim

1. Read `mission.md`, then the decisions in `decided`, then what the contract points to. Nothing else is required reading.
2. Check that the mission is `ready` and its `depends_on` are `done`. Otherwise stop and say why.
3. Create the mission's branch from the default branch (`mis/MIS-nnnn-slug`, or the pattern of `work/README.md`). Commit only `status = "running"` in `mission.md`, and the tickets of `closes` set `in_progress`. Push it at once. If the push is rejected because the branch exists, another agent has the mission: stop, change nothing, and say so.
4. Note the time: the `budget` counts from here.

## Work

- Tests first where there is behaviour: a commit of tests, then a commit of code.
- Run the repository's check and `python3 .nanofactory/check.py` locally before each push.
- `touches` is indicative: edit what the mission needs, and note each deviation for the report.
- Write only the mission's folder, the code, and the tickets it creates or closes. Never `plan.md`, a delivery, `product.md` or `architecture.md`: if one is false, say so in the report.
- Stop and ask on the cases of `METHOD.md` section 6 only (`status = "human"`, question as a `QST` in `work/tickets/triage/`). For the rest, decide and note it.
- A non-blocking finding becomes a ticket from `.nanofactory/templates/ticket.md` in `work/tickets/triage/MIS-nnnn-slug.md`, with `id = ""`, and you go on. Never give it a number.
- **Budget.** When the session time passes `budget`, stop: write the report with what is done and what is left, `budget_exceeded = true`, `status = "problem"`, push, and hand over. Do not start a new approach past the budget.

## Review, only if `review` is not empty

Set `status = "review"` and follow `.nanofactory/review.md`: start a fresh sub-agent, or ask the orchestrator or the owner for a fresh session, with the contract and the diff. One round of fixes at most. Still not valid: `status = "problem"`, and the owner decides.

## Close

1. Write `report.md` from `.nanofactory/templates/report.md`, with every field of its front matter.
2. Go through checklist B line by line.
3. Set `status = "done"`, the tickets of `closes` `done` with `closed_by` set.
4. These tracking changes go in the same pull request as the code.
5. Push, open the pull request: what was verified, what was not. CI is the gate. Merge only under the rule of `METHOD.md` section 10.

Tell the owner, or the orchestrator, in a few lines: done or not, what was checked, what remains.
