+++
id = "DLV-0021"
title = "Guided migrations: a preset's new version brings tasks with proofs, and the lock moves only when every proof holds"
status = "planned"
goal = "A preset version that changes a library or a folder layout reaches a repository as mechanical steps, guided tasks with proofs and human sign-offs, and `codebase update` moves the lock only when all of them hold."
origin = "human"
initiative = ""
plan = "DEC-0089"
appetite = "2 weeks"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

Builds on the update of DLV-0002 (DEC-0044) and on presets (DLV-0019).

## Exit criteria

- [ ] A migration folder holds `migration.toml` with `[[step]]` and `[[task]]` entries and a `GUIDE.md`; a task without a `proof` is refused when the preset is read (DEC-0089 §1).
- [ ] Proofs supported: a rule passes, a duty passes on named projects, a file exists or is absent, a dependency is absent, a pattern no longer occurs, a human sign-off.
- [ ] `codebase update` applies the steps, writes `.codebase/update/GUIDE.md` with each task's state and the places still failing, and stops; `--continue` re-checks every proof; `--sign <task>` records a name and a date (DEC-0089 §2, §3).
- [ ] The lock moves only when every proof holds and `check` passes under the new version; until then `codebase status` reports the migration with its count of tasks done.
- [ ] Shown end to end on a fixture: a preset moving a project from one database library to another, finished by an agent from the guide alone.

## Risks

Weak proofs let a migration pass half done: the fixture must show a proof failing on a partial change. Codebase runs no command and calls no model (DEC-0089 §5): a codemod is a task for the agent, never a step.

## Out of scope

Fleet-wide migration runs (DLV-0009), work orders for migration tasks in `codebase brief` (DLV-0022).
