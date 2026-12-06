# Nanofactory: the method

Nanofactory is the Minifactory work model kept in plain files. There is no CLI, no server and no tool to install beyond a check script. It is a temporary base: entities, prefixes, field names and states are those of Minifactory's accepted decisions (`forgeron-sh/minifactory`, `work/decisions/`), so that a repository can move to Minifactory later by importing its `work/` folder.

The method aims for speed with agents working in parallel. It keeps rigour where the evidence shows it pays: written decisions, short mission contracts, measured choices (the bench), and an independent review of risky changes only. Git is the database and the lock: every rule below exists so that parallel agents never write the same file.

Managed by the `nanofactory` layer: do not edit the files of `.nanofactory/` in a repository; change them in `forgeron-sh/nanofactory` and update the layer.

## 1. Principles

1. **One agent per mission.** The same session codes, checks and closes the mission. A second agent appears only for a targeted review (section 7). An orchestrator may run several missions at once (section 10).
2. **One gate: the repository's check, in CI**, plus `.nanofactory/check.py` on `work/` and the checklist at the end of a mission (`checklist.md`).
3. **Decisions are the authority.** An `accepted` decision wins over any other document. A `proposed` one is not settled. Only a human accepts, rejects or supersedes a decision.
4. **The right mission before the mission done right.** Every mission belongs to the active delivery; every delivery serves an initiative or a ticket the owner chose.
5. **A mission writes only its own files**: its folder, the code, and the tickets it creates or closes. Shared files (`plan.md`, deliveries, `product.md`, `architecture.md`) are written by planning, never by a mission. Two missions in parallel therefore never conflict on `work/`.
6. **One writer per number.** Mission numbers are assigned when the contract is written; ticket numbers when the ticket is sorted (section 3).
7. **Tracking travels with the code.** Statuses, report and ticket states change in the same pull request as the code.
8. **Nothing accumulates unread.** Non-blocking findings become tickets in triage, sorted when a delivery ends.

## 2. The folders

```
work/
  README.md                       how this repository applies the method (yours)
  product.md                      Identity, glossary (TRM) and features (FEAT)
  architecture.md                 components, conventions, pitfalls, libraries and tools (optional)
  plan.md                         the initiatives and deliveries in order: what is active, what is next
  initiatives/INI-nnnn-slug.md    a measured outcome over a period
  pitches/PIT-nnnn-slug.md        a shaped proposal, before any mission (optional)
  deliveries/DLV-nnnn-slug.md     a goal, its exit criteria
  decisions/DEC-nnnn-slug.md
  benches/BEN-nnnn-slug/          a measured choice between options
  research/RES-nnnn-slug.md       what was learnt, with its sources
  missions/MIS-nnnn-slug/         mission.md, report.md, review.md if reviewed
  tickets/DEF-nnnn-slug.md        one file per ticket (DEF, RSK, DBT, TSK, REQ, QST)
  tickets/triage/MIS-nnnn-slug.md tickets found during a mission, not numbered yet
  archive/                        what a migration kept from an older system (optional)
```

The templates are in `.nanofactory/templates/`. `.nanofactory/check.py` validates the folder (section 9).

## 3. The entities

All front matter is TOML between `+++` lines. Each prefix has its own counter, with at least four digits; the next number is the highest existing one plus one. A repository keeps the numbers it already has.

Numbers have one writer each:

- **Missions**: the orchestrator, or the owner, assigns the number when the contract is written (`nf-next`). Parallel sessions never pick a number themselves.
- **Tickets**: a ticket found during a mission is born without a number, in `work/tickets/triage/MIS-nnnn-slug.md` (the mission that found it, then a slug). It gets its number, and moves to `work/tickets/`, only when `nf-plan` sorts it. A ticket the owner or planning writes directly may be numbered at once, by that single writer.
- **Decisions, deliveries, initiatives, pitches, benches, research**: written by planning or the owner, one at a time.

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

**Delivery.** A goal and its exit criteria: `goal`, `origin` (`pitch`, `steward`, `human`), `initiative`, `plan`, an appetite. A delivery does not list its missions: they are the missions whose `delivery` field names it.

**Mission.** One pull request of one to a few hours of agent work, described by behaviour: `delivery`, `decided`, `closes` (tickets), `context`, `touches`. Nanofactory adds four fields the Minifactory model does not have: `mode` (`afk`: the agent finishes alone; `hitl`: a person must take a named decision), `review` (the triggers of section 7), `depends_on`, and `budget` (minutes of agent time; section 4).

**Ticket.** Work to do, one file: a bug (`DEF`), a risk (`RSK`), a debt (`DBT`), a task (`TSK`), a request (`REQ`) or a question (`QST`). Front matter: `id`, `title`, `status`, `priority` (`high`, `medium`, `low`, or empty), `source` (where it came from), `closed_by` (the mission that closed it); then a free body with the scenario, evidence and links. A question has its own states, `open`, `answered`, `assumed`, and a `blocking` flag; when it closes, its answer goes where it binds future work: a decision, an entry of `product.md` or `architecture.md`, or another ticket. A ticket in triage has `id = ""` and its type in `type`.

**Decision.** What is decided, why, what was set aside, and its consequences, with `kind` (`product`, `architecture`, `process`), `gain`, `risk`, `size` (`XS` to `XL`) and `size_means`, `review_if`, and `from` (a pitch, a bench, a question, a ticket, or the owner). A `## Delta` section lists the entries of `product.md` and `architecture.md` it adds (`+`), changes (`~`) or removes (`-`); they are applied by hand, in the same pull request, when the owner accepts it. An accepted decision is never rewritten: a later one supersedes or amends it.

**Bench.** A rational choice between options, measured (section 5).

**Research.** What was learnt, so that nobody looks it up twice: `kind` (`benchmark`, `survey`, `study`, `watch`), sources with their date, `checked`, and `feeds` (what it is used by).

**Product and architecture.** The current state of what the product is and how it is built. They change only through a decision's delta, or a question's answer.

## 4. The cycle

1. **Plan** (`nf-plan`): keep `plan.md` true. One delivery is `active`. Shape a pitch when a delivery needs one. When a delivery ends, sort the tickets in triage and read the reports.
2. **Write the next mission** (`nf-next`): it serves the active delivery; it gets its number and a `budget`; lint it with checklist A; set it `ready`. In `hitl` mode, wait for the owner.
3. **Claim** (`nf-run`): create the mission's branch on `origin` with one commit that sets `status = "running"`. The branch is the lock (section 10). If the push is rejected because the branch exists, another agent has the mission: stop.
4. **Run** (`nf-run`): tests first where there is behaviour (a commit of tests, then the code). The repository's check passes locally. When the session time passes the `budget`, stop: write where you stand in the report, set `budget_exceeded = true` and `status = "problem"`, push, and hand over.
5. **Review, only if a trigger applies** (`nf-review`): `review`, one pass by a fresh session, at most one round of fixes.
6. **Close** (`nf-run`): checklist B, `report.md` with its front matter, `done`, the tickets in `closes` move with it, the pull request. CI is the gate. The merge follows the rule of section 10.

A choice between real options goes through `nf-decide`. If it needs measuring, `nf-bench` first.

## 5. The bench

A bench answers "which option?" with measures, not opinions. In `benches/BEN-nnnn-slug/`:

- `bench.md`: `kind` (`tech`, `product`, `process`), who asked and for what (`asked_by`, `for`), the problem, the constraints taken from decisions and `architecture.md`, the criteria weighted `must`, `high` or `low`;
- `rounds.md`: one entry per workshop round with the owner (who, what, what it changes), appended, never rewritten;
- `try/`: the script that measures, and one throwaway folder per option.

The steps: **frame**; **research** (candidates that break a constraint are dropped; what is learnt becomes `RES` entries); **options** side by side; **try** the same small task with each option, measured by the same script; **workshop** with the owner; **recommend** one option with its confidence and evidence; **decide**: a `proposed` decision with `from = "BEN-nnnn"`, whose gain, risk and size come from the measures and whose delta writes the libraries, tools or conventions chosen.

## 6. When to stop and ask

The agent stops, writes the question (a `QST` ticket in triage when it outlives the session) and sets the mission `human`, when:

1. the work would change an `accepted` decision, or build on a `proposed` one;
2. the work would change a public API, a contract's meaning, a data schema or a dependency rule;
3. the acceptance is ambiguous, or two real options exist (that is a decision);
4. the mission does not serve the active delivery;
5. a targeted review still blocks after one round of fixes;
6. the change needs a security trade-off, or accepts a risk.

It also stops, with `problem`, when the `budget` is exceeded (section 4).

A file outside `touches` is not a reason to stop: for the agent running the mission, `touches` is indicative. Edit it if the mission needs it, and name the deviation in the report. (The orchestrator uses `touches` to decide what may run in parallel.)

## 7. The targeted review

A second, fresh session reviews the mission only when its `review` field names a trigger:

- `fs`: paths, archives, links, file deletion or overwriting;
- `secrets`: credentials, tokens, anything that could print or send them;
- `input`: parsing data that comes from outside;
- `concurrency`: locks, caches and their keys, processes, parallel runs;
- `contract`: a public API, a format or a schema that others rely on;
- `data`: anything that can lose or corrupt user data.

The procedure is in `review.md`: one pass aimed at the riskiest invariant the contract names; a finding blocks only with a test that fails on the reviewed commit; one round of fixes; then a human decides. Without a trigger there is no review: CI and the checklist are enough.

## 8. Telemetry: the report's front matter

Each mission's `report.md` opens with machine-readable front matter, so that an orchestrator decides without reading prose and planning can count:

| Field | Content |
| --- | --- |
| `mission` | `MIS-nnnn` |
| `date` | the day it closed |
| `minutes` | session time, measured or declared |
| `budget` | the contract's budget, copied |
| `budget_exceeded` | `true` or `false` |
| `review` | the triggers, or `[]` |
| `verdict` | `valid`, `not_valid`, or `""` without review |
| `blocking` | blocking findings of the review, `0` without review |
| `cause` | what cost time: `contract`, `infra`, `scope`, `review-loop`, `none` |
| `verified` | the checks that passed, one short string each |
| `not_verified` | what was not checked |
| `deviations` | files outside `touches`, tests changed after their commit, other departures from the contract |
| `tickets_created` | paths of the triage tickets the mission wrote |

There is no shared log file: when a delivery ends, `nf-plan` reads the front matter of its missions' reports. If a cause repeats, it proposes a decision to change the method.

## 9. The check of `work/`

`python3 .nanofactory/check.py` (Python 3.11 or later, standard library only) validates `work/`: known states per entity, unique ids, file names that match their ids, a `delivery` that exists, `decided` naming only accepted decisions, `depends_on` naming existing missions, numbered tickets in `work/tickets/` and unnumbered ones in `work/tickets/triage/`, and the report front matter of every `done` mission. It prints one line per error and exits 1 if there is any. Run it in the repository's check, in CI.

A repository that migrated from an older system writes `work/nanofactory.toml` with a `[legacy]` table: the highest number per prefix before the migration (`MIS = 123`, `DEC = 80`). Entities numbered at or below it are history: they are exempt from the checks that 0.3.0 introduced (states, `decided`, `closes`, report front matter, a report on done missions), while their front matter must still parse and their ids stay unique. An optional `ignore = ["folder"]` skips folders of `work/`; `archive/` is never read.

## 10. Orchestration and merging

An orchestrator is an agent that runs missions through other agents (skill `nf-orchestrate`). It may run several missions at once because of three rules:

- **The branch is the lock.** A mission is taken once its branch exists on `origin`. The agent's first push creates the branch with a commit that sets `status = "running"`; git refuses to create a branch that exists, so the first push wins and the other agent stops. The default branch name is `mis/MIS-nnnn-slug`; a repository may set another pattern in `work/README.md`.
- **Parallel only on disjoint `touches`.** Two missions run at the same time only if their `touches` do not overlap and neither depends on the other.
- **Main must be green.** If the default branch's CI is red, the next mission is the one that makes it green.

**The merge rule.** The orchestrator may merge a mission's pull request alone when the mission is `afk`, its `review` is `[]`, its status is `done`, and CI is green. The owner merges everything else: `hitl` missions, reviewed missions, decisions, and changes to the plan. The orchestrator never changes the status of a decision.

Missions waiting on a person (`human`, `problem`, `hitl` drafts) are collected into one digest for the owner; the orchestrator goes on with the rest.

## 11. Where Nanofactory differs from Minifactory, on purpose

- **Review**: targeted, on triggers, instead of a review of every mission (Nanofactory DEC-0002).
- **`touches`**: indicative for the agent, not checked in CI; used by the orchestrator for scheduling.
- **Mission states**: `checks` and `held` are left out (CI is the check; nothing holds a mission without a server).
- **Mission fields** `mode`, `review`, `depends_on` and `budget` are Nanofactory extensions.
- **Tickets in triage** have no number until they are sorted; Minifactory numbers on creation, with one store as the single writer.
- **No delivery mission list and no log file**: both are derived from the missions and their reports, so that missions never write shared files.
- **Claim by branch** stands in for Minifactory's sessions and their leases.
- **The merge rule** (section 10) is local to Nanofactory.
- **Left out**, because they only make sense with a CLI or a server: sessions and drives, milestones and fixes as entities (they are commits and sections), incidents (`ALR`), gate policies and timers, automatic routing of questions, health, cost and the optimizer, scheduled stewards, releases (a changelog is enough), sketches as entities (a link to a file is enough).
