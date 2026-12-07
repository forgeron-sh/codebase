+++
id = "DEC-0089"
title = "A preset migration combines mechanical steps, guided tasks for an agent each with a proof Codebase checks, and human sign-offs; the lock moves only when every proof holds"
status = "accepted"
kind = "architecture"
gain = "Changes that no data migration can express (a library replaced, a folder renamed with its imports, a new architecture) reach every repository with instructions an agent can follow and a definition of done that Codebase verifies."
risk = "A proof that is too weak lets an unfinished migration pass; repositories can stay half-migrated for a long time."
size = "M"
size_means = "The task and proof format in a migration, the state under `.codebase/update/`, `--continue` and `--sign`, and the migration status in `codebase status`; built on the handoff of DEC-0044."
review_if = "A migration is marked complete while its preset's `check` fails afterwards, or migrations stay in progress for weeks across the fleet."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

`docs/migrations.md` describes migrations as data (move a file, set a key, rename a project); a migration never runs a command (CBK-0425). DEC-0044 (accepted) hands a conflicted update to an agent: `codebase update --handoff` writes `.codebase/update/GUIDE.md`, the agent edits with its own tools, `--continue` re-runs `check` and refuses leftover markers and edits outside the listed files; Codebase never calls a model.

The owner observed on 2026-12-07 that replacing Kysely with Prisma, renaming a folder, or reorganising the contract can hardly be written as a data migration, and asked whether, with agents, a migration should rather be an instruction file and a to-do list that validates it. Most of such a change is code an agent can write; what an agent's own "done" cannot be is the proof.

This decision extends DEC-0044 from conflicts to planned migrations, and extends the migration format of `docs/migrations.md`.

## Decision

1. **A migration has three kinds of entries**, in one folder of the preset (`migrations/v<X.Y.Z>/<id>/`): `migration.toml` and a `GUIDE.md` for agents.
   - `[[step]]` **mechanical**: the existing data operations, applied by Codebase, deterministic.
   - `[[task]]` **guided**: `do` (what to achieve, in a sentence) and `proof`, which Codebase checks. A proof is one or more of: a rule passes (including rules the new preset version turns on), a duty passes on named projects, a file exists or is absent, a dependency is absent, a pattern no longer occurs. A task without a proof is refused when the preset is read.
   - `[[task]]` with `proof = { human = true }`: a sign-off by a person, recorded with a name and a date.
2. **`GUIDE.md`** states the intent, examples before and after, pitfalls and the order of tasks; Codebase copies it to `.codebase/update/GUIDE.md` with the state of each task and the places still failing (for example the files that still import the old library).
3. **The run**: `codebase update` applies the mechanical steps, writes the guide and the state, and stops. `codebase update --continue` re-checks every proof and updates the state. `codebase update --sign <task>` records a human sign-off. The lock moves to the new preset version only when every proof holds and the repository's `check` passes under the new version; until then `codebase status` reports the migration in progress with its count of tasks done.
4. **Proofs come from the preset first.** The new version's rules and duties are the main acceptance test; a migration adds proofs only for what they do not cover.
5. **Codebase still runs no command for a migration and calls no model.** A tool's own codemod may be named in the guide as a task for the agent to run.

## Options set aside

- **Data migrations only**: cannot express a library replacement or a change of architecture.
- **Instructions only, checked off by the agent**: the agent's word is not a proof; a half-done migration would move the lock.
- **Codebase runs codemods or a model itself**: against DEC-0044 and CBK-0425; the agent and its tools belong to the user.

## Consequences

A preset author writes a major version as steps, tasks with proofs and a guide. A fleet view can show how far each repository is in a migration. A weak proof is the main risk: a preset's fixtures should include a repository that fails each proof.

## Delta

- `+ FEAT-0004` Guided migrations: mechanical steps, tasks with proofs and human sign-offs; `codebase update --continue` and `--sign`; the lock moves only when every proof holds. Status: proposed.
- `+ CNV-0008` Every guided task of a migration has a proof that Codebase checks; a task without one is refused.
