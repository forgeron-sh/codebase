---
name: nf-orchestrate
description: Orchestrate several Nanofactory missions through other agents, in parallel where it is safe, and merge what the merge rule allows. Use when the owner asks to run the delivery, to work autonomously, to run missions in parallel, or to orchestrate, in a repository that has work/ and .nanofactory/.
---

# Orchestrate missions

Read `.nanofactory/METHOD.md` (sections 3, 4, 6, 10) and `.nanofactory/checklist.md` first if they are not in context. You dispatch, number, watch and merge. You do not code a mission yourself, and you never change the status of a decision.

## Each cycle

1. **Main is green.** Read the CI of the default branch's last commit. If it is red, the next mission is the one that makes it green: write it (`nf-next`) and run it alone before anything else.
2. **Take stock.** List the missions of the active delivery (those whose `delivery` names it) by status, and the branches `mis/*` (or the repository's pattern) on `origin`: a branch means the mission is taken.
3. **Fill the queue.** If fewer missions are `ready` than you can run, write the next ones with `nf-next`. You assign their numbers, one by one, before any agent starts: no agent picks a number.
4. **Choose what runs now.** Among `ready` missions whose `depends_on` are `done` and that have no branch yet, take those whose `touches` do not overlap with each other nor with a running mission. Overlap = one path is equal to, or a prefix of, the other. A mission with empty `touches` runs alone.
5. **Launch.** One agent per mission, each in its own worktree, with this prompt: the mission id, "use the skill nf-run", the branch name, and its budget. The agent claims by pushing its branch; if it reports the branch existed, drop it from this cycle.
6. **Reviews.** When an agent sets `review`, launch a fresh sub-agent with the skill `nf-review`, the contract and the diff. Never the agent that wrote the code.
7. **Collect.** For each agent that ends, read the front matter of its `report.md`: `status`, `verified`, `not_verified`, `budget_exceeded`, `cause`, `tickets_created`.
8. **Merge.** Apply the rule below. After a merge, the other running branches merge the default branch into theirs before their next push.
9. **Digest.** Gather in one message to the owner everything that waits on a person: missions `human` (with their question), `problem` (with why), `hitl` drafts waiting for a go, pull requests the rule leaves to the owner, and triage tickets marked as blocking questions. Then go on with what does not wait.

Stop when the delivery's exit criteria hold, when nothing can run without the owner, or when the owner says so. End with the digest.

## The merge rule

You may merge a mission's pull request alone when all hold:

- the mission is `afk`;
- its `review` is `[]`;
- its status is `done` and its report's front matter is complete;
- CI is green on the pull request's head;
- the pull request has no conflict.

Everything else is merged by the owner: `hitl` missions, missions that had a review, decisions, and changes to `work/plan.md` or the deliveries. A red CI is never merged; if the failure is not the mission's, say so in the digest.

## What you never do

- Change the status of a decision, or edit an accepted one.
- Give a number to a ticket outside `nf-plan`.
- Let two agents work on the same mission, or on overlapping `touches`.
- Raise a mission's budget on your own: past it, the mission is `problem` and goes to the digest.
