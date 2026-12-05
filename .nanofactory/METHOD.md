# Nanofactory: the method

Nanofactory is the Minifactory work model kept in plain files. There is no CLI, no server and no tool to install. It is a temporary base: entities, prefixes, field names and states are those of Minifactory's accepted decisions (`forgeron-sh/minifactory`, `work/decisions/`), so that a repository can move to Minifactory later by importing its `work/` folder.

The method aims for speed. It keeps rigour where the evidence shows it pays: written decisions, short mission contracts, measured choices (the bench), and an independent review of risky changes only.

Managed by the `nanofactory` layer: do not edit the files of `.nanofactory/` in a repository; change them in `forgeron-sh/nanofactory` and update the layer.

## 1. Principles

1. **One agent by default.** The same session plans, codes, checks and closes the mission. A second agent appears only for a targeted review (section 7).
2. **One gate: the repository's check, in CI.** Plus the checklist at the end of a mission (`checklist.md`).
3. **Decisions are the authority.** An `accepted` decision wins over any other document. A `proposed` one is not settled. Only a human accepts, rejects or supersedes a decision.
4. **The right mission before the mission done right.** Every mission belongs to the active delivery; every delivery serves an initiative or a ticket the owner chose.
5. **Tracking travels with the code.** Statuses, report, ticket states and the log line are updated in the same pull request as the code.
6. **Nothing accumulates unread.** Non-blocking findings become tickets in `triage`, sorted when a delivery ends.

## 2. The folders

```
work/
  README.md                       how this repository applies the method (yours)
  product.md                      Identity, glossary (TRM) and features (FEAT)
  architecture.md                 components, conventions, pitfalls, libraries and tools (optional)
  plan.md                         the initiatives and deliveries in order: what is active, what is next
  tickets.md                      every ticket in one table
  initiatives/INI-nnnn-slug.md    a measured outcome over a period
  pitches/PIT-nnnn-slug.md        a shaped proposal, before any mission (optional)
  deliveries/DLV-nnnn-slug.md     a group of missions under one goal
  decisions/DEC-nnnn-slug.md
  benches/BEN-nnnn-slug/          a measured choice between options
  research/RES-nnnn-slug.md       what was learnt, with its sources
  missions/MIS-nnnn-slug/         mission.md, report.md, review.md if reviewed
  log.md                          one line per mission: the telemetry of the method
```

The templates are in `.nanofactory/templates/`.

## 3. The entities

All front matter is TOML between `+++` lines. Each prefix has its own counter: the next number is the highest existing one plus one, with at least four digits. A repository keeps the numbers it already has. When several sessions work in parallel, the person who starts them assigns the numbers.

The chain is **Initiative > Pitch > Delivery > Mission > Ticket**. Pitches are optional: a delivery may come straight from the owner.

| Entity | Prefix | States | Moves |
| --- | --- | --- | --- |
| Initiative | `INI` | `draft`, `planned`, `active`, `review`, `achieved`, `dropped` | `planned` cites an accepted decision; `active` is the owner's go |
| Pitch | `PIT` | `idea`, `exploring`, `shaped`, `bet`, `dropped` | `bet` = the owner accepts the decision that authorises it; a bet creates a delivery |
| Delivery | `DLV` | `draft`, `planned`, `active`, `review`, `done`, `abandoned` | `planned` cites an accepted decision; `active` is the owner's go |
| Mission | `MIS` | `draft`, `ready`, `running`, `review`, `human`, `done`, `problem`, `abandoned` | the agent; `human` = waiting for a person |
| Ticket | `DEF`, `RSK`, `DBT`, `TSK`, `REQ`, `QST` | `triage`, `backlog`, `shaping`, `planned`, `in_progress`, `done`, `wont_do` | `planned`, `in_progress` and `done` follow the mission that lists the ticket in `closes` |
| Decision | `DEC` | `proposed`, `accepted`, `rejected`, `superseded` | only a human |
| Bench | `BEN` | `asked`, `researching`, `trying`, `workshop`, `recommended`, `decided`, `dropped` | `workshop` = waiting for the owner |
| Research | `RES` | `current`, `stale` | `stale` when its `checked` date is too old for what it feeds |

**Initiative.** An outcome over a period, with a measure: `why`, `measure`, `target`, `current` (with its history), `period`, `plan` (the decision that plans it).

**Pitch.** A Shape Up proposal: problem, appetite, solution, rabbit holes, no-gos, the delta it would bring to `product.md`. Never missions inside a pitch.

**Delivery.** A goal and the missions that reach it: `goal`, `origin` (`pitch`, `steward`, `human`), `initiative`, `plan`, an appetite and exit criteria.

**Mission.** One pull request of one to a few hours of agent work, described by behaviour: `delivery`, `decided`, `closes` (tickets), `context`, `touches`. Nanofactory adds three fields the Minifactory model does not have: `mode` (`afk`: the agent finishes alone; `hitl`: a person must take a named decision), `review` (the triggers of section 7) and `depends_on`.

**Ticket.** Work to do, one row of `tickets.md`: a bug (`DEF`), a risk (`RSK`), a debt (`DBT`), a task (`TSK`), a request (`REQ`) or a question (`QST`). A question has its own states, `open`, `answered`, `assumed`, and a `blocking` flag; when it closes, its answer goes where it binds future work: a decision, an entry of `product.md` or `architecture.md`, or another ticket.

**Decision.** What is decided, why, what was set aside, and its consequences, with `kind` (`product`, `architecture`, `process`), `gain`, `risk`, `size` (`XS` to `XL`) and `size_means`, `review_if`, and `from` (a pitch, a bench, a question, a ticket, or the owner). A `## Delta` section lists the entries of `product.md` and `architecture.md` it adds (`+`), changes (`~`) or removes (`-`); they are applied by hand, in the same pull request, when the owner accepts it. An accepted decision is never rewritten: a later one supersedes or amends it.

**Bench.** A rational choice between options, measured (section 5).

**Research.** What was learnt, so that nobody looks it up twice: `kind` (`benchmark`, `survey`, `study`, `watch`), sources with their date, `checked`, and `feeds` (what it is used by).

**Product and architecture.** The current state of what the product is and how it is built. They change only through a decision's delta, or a question's answer.

## 4. The cycle

1. **Plan** (`nf-plan`): keep `plan.md` true. One delivery is `active`. Shape a pitch when a delivery needs one. When a delivery ends, sort the tickets in `triage`.
2. **Write the next mission** (`nf-next`): it serves the active delivery; lint it with checklist A; set it `ready`. In `hitl` mode, wait for the owner.
3. **Run** (`nf-run`): `running`. Tests first where there is behaviour (a commit of tests, then the code). The repository's check passes locally. Write `report.md`.
4. **Review, only if a trigger applies** (`nf-review`): `review`, one pass by a fresh session, at most one round of fixes.
5. **Close** (`nf-run`): checklist B, `done`, the tickets in `closes` move with it, a line in `log.md`, the pull request. CI is the gate.

A choice between real options goes through `nf-decide`. If it needs measuring, `nf-bench` first.

## 5. The bench

A bench answers "which option?" with measures, not opinions. In `benches/BEN-nnnn-slug/`:

- `bench.md`: `kind` (`tech`, `product`, `process`), who asked and for what (`asked_by`, `for`), the problem, the constraints taken from decisions and `architecture.md`, the criteria weighted `must`, `high` or `low`;
- `rounds.md`: one entry per workshop round with the owner (who, what, what it changes), appended, never rewritten;
- `try/`: the script that measures, and one throwaway folder per option.

The steps: **frame**; **research** (candidates that break a constraint are dropped; what is learnt becomes `RES` entries); **options** side by side; **try** the same small task with each option, measured by the same script; **workshop** with the owner; **recommend** one option with its confidence and evidence; **decide**: a `proposed` decision with `from = "BEN-nnnn"`, whose gain, risk and size come from the measures and whose delta writes the libraries, tools or conventions chosen.

## 6. When to stop and ask

The agent stops, writes the question (as a `QST` ticket when it outlives the session) and sets the mission `human`, when:

1. the work would change an `accepted` decision, or build on a `proposed` one;
2. the work would change a public API, a contract's meaning, a data schema or a dependency rule;
3. the acceptance is ambiguous, or two real options exist (that is a decision);
4. the mission does not serve the active delivery;
5. a targeted review still blocks after one round of fixes;
6. the change needs a security trade-off, or accepts a risk.

A file outside `touches` is not a reason to stop: in Nanofactory `touches` is indicative. Edit it if the mission needs it, and name the deviation in the report.

## 7. The targeted review

A second, fresh session reviews the mission only when its `review` field names a trigger:

- `fs`: paths, archives, links, file deletion or overwriting;
- `secrets`: credentials, tokens, anything that could print or send them;
- `input`: parsing data that comes from outside;
- `concurrency`: locks, caches and their keys, processes, parallel runs;
- `contract`: a public API, a format or a schema that others rely on;
- `data`: anything that can lose or corrupt user data.

The procedure is in `review.md`: one pass aimed at the riskiest invariant the contract names; a finding blocks only with a test that fails on the reviewed commit; one round of fixes; then a human decides. Without a trigger there is no review: CI and the checklist are enough.

## 8. Telemetry: `log.md`

One line per mission, written when it closes, in the same pull request:

| Column | Content |
| --- | --- |
| Mission | `MIS-nnnn` |
| Date | the day it closed |
| Minutes | session time, measured or declared ("about") |
| Review | `none` or the triggers |
| Blocking | blocking findings of the review, `0` without review |
| Cause | for anything that cost time: `contract`, `infra`, `scope`, `review-loop`, `none` |
| Note | one line |

When a delivery ends, read its lines. If a cause repeats, propose a decision to change the method.

## 9. Where Nanofactory differs from Minifactory, on purpose

- **Review**: targeted, on triggers, instead of a review of every mission (Nanofactory DEC-0002).
- **`touches`**: indicative, not checked in CI.
- **Mission states**: `checks` and `held` are left out (CI is the check; nothing holds a mission without a server).
- **Left out**, because they only make sense with a CLI or a server: sessions and drives, milestones and fixes as entities (they are commits and sections), incidents (`ALR`), gate policies and timers, automatic routing of questions, health, cost and the optimizer, scheduled stewards, releases (a changelog is enough), sketches as entities (a link to a file is enough).
