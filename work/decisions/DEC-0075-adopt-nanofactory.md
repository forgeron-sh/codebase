+++
id = "DEC-0075"
title = "The repository plans and records its work with the Nanofactory method v0.2"
status = "proposed"         # proposed | accepted | rejected | superseded; only a human changes it
kind = "process"            # product | architecture | process
gain = "One agent per mission, a review only on named triggers, and a work/ folder in the Minifactory model, so it can later be imported into Minifactory."
risk = "Missions without a trigger merge with CI and the checklist as their only gate; a defect a review would have caught can reach main."
size = "M"                  # XS | S | M | L | XL
size_means = "One migration of work/ by hand, no change to code or tests; every later mission follows the new method."
review_if = "log.md shows a cause repeating over a delivery, or a defect reaches main on a mission that had no review trigger."
from = "human"              # PIT-nnnn | BEN-nnnn | QST-nnnn | a ticket | human
supersedes = ["DEC-0065"]   # local convention of this repository, kept beside the template's fields
superseded_by = ""
amended_by = []
+++

## Context

Since DEC-0065 (which superseded DEC-0052), a mission runs in its own thread with a coder, a fresh reviewer, one targeted fix round and the full gate once in CI, as `work/FLOW.md` and `work/prompts/` describe. Reports and reviews lived in `work/runs/`, non-blocking findings in `work/notebook/`, the cost in `work/flow-log.md`.

On 2026-12-05 the owner asked to port Nanofactory into this repository now, by migration, while Codebase itself is reworked: keep the existing numbers (DEC, MIS, NB), convert mechanically, do not rewrite history. The Codebase layer `nanofactory` cannot be used yet, so its files were copied by hand, and its `AGENTS.md` region was written between the markers the layer would use.

## Decision

The repository adopts Nanofactory v0.2 (`.nanofactory/METHOD.md`):

- one agent runs a mission end to end; a second, fresh agent reviews only when the mission's `review` field names a trigger (`.nanofactory/review.md`); the repository's check in CI is the gate, with the checklist (`.nanofactory/checklist.md`);
- `work/` follows the Nanofactory layout: `plan.md`, `product.md`, `architecture.md`, `tickets.md`, `log.md`, `deliveries/`, `missions/MIS-nnnn-slug/` (mission, report, reviews), `decisions/`, `initiatives/`, `pitches/`, `benches/`, `research/`;
- the former initiatives become deliveries with the same number (INI-nnnn = DLV-nnnn); prose that names INI-nnnn is not rewritten;
- the open notebook notes become tickets in `triage`; the notebook, `FLOW.md` and `prompts/` are kept read-only in `work/archive/`.

It supersedes DEC-0065, the one accepted process decision about how a mission runs. DEC-0052 is already superseded by DEC-0065. Neither file is edited by this decision; when the owner accepts it, DEC-0065's status becomes `superseded` by hand.

## Options set aside

- **Keep the DEC-0065 flow.** Every mission pays a full review and its bookkeeping in four places (`runs/`, `notebook/`, `flow-log.md`, the initiative's Log).
- **Wait for the Codebase layer.** The owner asked for the port now; the files are copied so that a later adoption of the layer merges cleanly.
- **Rewrite the history into the new form** (renumber, edit bodies, turn notes into tickets with new texts). Slow, and it would break the references in reports, reviews and commits.

## Consequences

- The four missions in `review` (MIS-0064, MIS-0091, MIS-0092, MIS-0093) keep their status and their review files; how they close under the new method is the owner's call.
- The existing decisions keep their own front matter (`withdrawn`, `kind = "tech"`, `supersedes`, `affects`); only new decisions use the v0.2 template.
- The rule of the former `work/README.md` that let a mission accept a `proposed` decision its scope needs ends: under Nanofactory only a human changes a decision's status.
- `design/12-roadmap.md` stays the reasoning behind the order of the deliveries; `work/plan.md` holds the order and the statuses.

## Delta

None: `work/product.md` and `work/architecture.md` were seeded by the migration (the Identity of `product.md` is the former `work/vision.md`) and this decision adds no entry to them.
