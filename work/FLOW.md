# How a mission is run

Settled by DEC-0052 (`proposed` until the owner accepts it). Two roles, two lanes.

The lane comes from the mission's `risk`, unless its front matter sets `lane`.

| | `light` (`T0`, `T1`) | `full` (`T2`) |
| --- | --- | --- |
| For | docs, ordinary code, nothing that writes into users' repositories, no security rule | security, release, schema-breaking, anything that writes into a repository from a remote source |
| Coder | one session, frozen checks first | one session, frozen checks first |
| Reviewer | one fresh session, one pass | a fresh session per round, up to 3 rounds |
| Reviewer's own work | fmt, clippy, tests, reads the check behind every milestone line, one targeted attempt to break the riskiest invariant | all of that, plus attacks from a scratch crate outside the repository, new checks replayed on the old code |
| Blocking findings | the coder session is resumed with them, once; a new review only if the fix goes beyond the findings | a fix round by the same coder, then a fresh reviewer |
| Non-blocking findings | the notebook | the notebook |

The reviewer is never the coder, and never edits code or tests. That does not change between lanes.

## Where things go

- Prompts: `work/prompts/` (`coder.md`, `reviewer-light.md`, `reviewer-full.md`). A launch says which prompt, which mission and which commit, nothing else.
- Per mission: `work/runs/MIS-nnnn/` holds `report.md` (coder), `review.md`, `review-2.md`... (reviewer) and `fix-round-1.md`... (coder). The mission file itself only gets its `status` and its Log.
- Notebook: `work/notebook/NB-nnnn-<slug>.md`, one trap per file, written from the reviews' "Notebook candidates", never deleted.
- Measure: `work/flow-log.md`, one row per mission.

## What the orchestrator does, and no more

- Starts the next mission: the first one with `status = "ready"` whose `depends_on` are all `done`. Independent ready missions may run in parallel, one branch each.
- One bookkeeping pull request per mission: the statuses, the notebook notes, the flow-log row and the next mission's `ready` travel together in it.
- A coder session stays open until the verdict, so a fix resumes it with its context instead of starting from scratch.
- Reviews are read for the verdict and the blocking findings; the rest goes to the notebook as it is.
- A notification that needs no action gets one line.

## Measure

`work/flow-log.md` records, for every mission, the lane, the sessions used, the minutes from launch to merge, the blocking findings the review found, and the rounds. A lighter lane stays only if it finds as many blocking findings as the full one would have, on work of the same kind.
