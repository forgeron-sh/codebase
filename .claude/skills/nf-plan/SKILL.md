---
name: nf-plan
description: Keep the plan of this repository true (Nanofactory method): initiatives, pitches, deliveries, and the tickets in triage. Use when the owner asks to plan or re-plan, to add an initiative, shape a pitch or start a delivery, when a delivery ends, or when tickets must be sorted.
---

# Plan with Nanofactory

Read `.nanofactory/METHOD.md` sections 3, 4 and 8 first if they are not in context. Planning is the only writer of `work/plan.md`, the deliveries, and ticket numbers.

## Keep `work/plan.md` true

1. Read `work/plan.md`, `work/product.md`, the active initiative and delivery, and the missions whose `delivery` names it.
2. Exactly one delivery is `active`. If none is, propose the next one to the owner; do not choose alone between two real options.
3. A new initiative: `.nanofactory/templates/initiative.md`, next `INI` number, a measure with `current` and `target`.
4. A new delivery: `.nanofactory/templates/delivery.md`, next `DLV` number, goal, appetite, exit criteria. It lists no missions. `planned` cites an accepted decision; `active` waits for the owner's go.
5. When the solution is unclear, shape a pitch first (`.nanofactory/templates/pitch.md`): problem, appetite, solution, rabbit holes, no-gos. A pitch never holds missions. The owner bets on it by accepting the decision that authorises it; the bet creates the delivery.
6. When a choice needs measuring, start a bench (`nf-bench`).

## End a delivery

1. Check each exit criterion with evidence. If one fails, say so; do not lower it without the owner.
2. Set it `done`; update the initiative's `current` if it moved, with its source.
3. Read the front matter of the reports of its missions: minutes against budget, `cause`, `blocking`, `budget_exceeded`. If a cause repeats, propose a decision on the method (`nf-decide`).
4. Sort the tickets (below), then propose the next delivery.

## Sort the tickets

For each file in `work/tickets/triage/`:

1. Give it its number: the highest number of its type in `work/tickets/` plus one. Set `id`, keep `type`.
2. Move it to `work/tickets/<ID>-slug.md`.
3. Set its status: `backlog` (worth doing later), `shaping` (needs a pitch or a bench), `wont_do` (with one word of reason in the body), or `planned` with a mission of the next delivery that lists it in `closes`.

Duplicates are merged into one ticket; the other gets `wont_do` with "duplicate of …". A question (`QST`) is answered where it binds future work: a decision, an entry of `work/product.md` or `work/architecture.md`, or another ticket. Then run `python3 .nanofactory/check.py`.

## Output

The changed files in one commit, `docs(work): ...`, in a pull request the owner merges. Tell the owner what is active and what the next mission should be.
