+++
id = "DEC-0081"
title = "The repository plans and records its work with the Nanofactory method 0.3"
status = "accepted"
kind = "process"
gain = "Agents run missions in parallel without touching the same files; one review only on named triggers; work/ in the Minifactory model, ready to import."
risk = "Missions without a trigger merge with CI and the checklist as their only gate; a defect a review would have caught can reach main."
size = "M"
size_means = "One scripted migration of work/, no change to code or tests; every later mission follows the new method."
review_if = "Report front matter shows a cause repeating over a delivery, or a defect reaches main on a mission that had no review trigger."
from = "human"
supersedes = ["DEC-0065"]
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-06, in chat, together with the migration it describes.


Since DEC-0065 (which superseded DEC-0052) a mission runs with a coder, a fresh reviewer, one targeted fix round and the full gate in CI, as `work/FLOW.md` and `work/prompts/` describe. Reports and reviews lived in `work/runs/`, findings in `work/notebook/` (103 notes open of 110 at the migration), the cost in `work/flow-log.md`. Parallel threads collided on numbers (NB-0116, NB-0123, NB-0127) and on the shared flow log.

## Decision

The repository adopts Nanofactory 0.3 (`.nanofactory/METHOD.md`, Nanofactory DEC-0006):

- one agent runs a mission end to end; a fresh agent reviews only when the mission's `review` field names a trigger; CI is the gate, with the checklists;
- a mission writes only its own folder, the code and the tickets it creates or closes; numbers are given by one actor;
- `work/` follows the Nanofactory layout, migrated by script: missions as folders with their former run files, initiatives as deliveries with the same number, open notes as ticket files with their body, the former flow in `work/archive/`.

It supersedes DEC-0065. Neither DEC-0065 nor DEC-0052 is edited; when the owner accepts this decision, DEC-0065's status becomes `superseded` by hand.

## Options set aside

- **Keep the DEC-0065 flow**: every mission pays a full review and its bookkeeping in four shared places.
- **Rewrite the history into the new form** (renumber, edit bodies): slow, and it breaks the references in reports, reviews and commits.

## Consequences

- The missions in `review` keep their status and review files; how they close is the owner's call.
- The existing decisions keep their front matter; new ones use the Nanofactory template.
- The rule of the former `work/README.md` that let a mission accept a `proposed` decision ends: only a human changes a decision's status.
- `design/12-roadmap.md` stays the reasoning behind the order of the deliveries; `work/plan.md` holds the order and the statuses.

## Delta

None: `work/product.md` (Identity = the former `work/vision.md`) and `work/architecture.md` were seeded by the migration.
