+++
id = "DEC-0087"
title = "A preset declares the presets it requires; presets resolve into one order, merge key by key, refuse unordered conflicts, and reach repositories by reference, generation, three-way merge or migration, in that order of preference"
status = "accepted"
kind = "architecture"
gain = "A way of building repositories (a TypeScript monorepo on Cloudflare, for example) can grow and carry its foundations with it, without each repository listing and ordering every layer by hand."
risk = "Dependency resolution between presets adds versions to reconcile and a new class of errors (two presets requiring incompatible versions of a third)."
size = "L"
size_means = "`requires` with resolution into the lock, key-by-key merge rules, conflict detection and the update order; changes to the contract, the lock and `codebase update`."
review_if = "Repositories need `ignore` often, or resolution conflicts appear between presets of the same organisation."
from = "human"
superseded_by = ""
amended_by = ["DEC-0091"]
+++

## Context

The owner accepted this decision on 2026-12-07.

Today a layer cannot include another: composition happens only in a repository's `extends` list (DEC-0016), so a repository must know and order every layer a way of building needs. The owner (2026-12-07) wants a preset to be "a way of doing common to several projects" that grows over time and carries many things with it: an architecture of folders, a core package, imposed dependencies. RES-0003 compared three composition models: single inheritance (Maven's parent POM, which had to add BOM import because a project has one parent), an ordered list where the last wins (Renovate presets, TypeScript `extends`, with per-option merging and `ignorePresets`), and a dependency graph with hard and soft ordering (devcontainer Features: `dependsOn`, `installsAfter`, cycles are errors). For updates, it found that referencing a shared config needs no merge, that generated files are kept honest by failing CI on manual edits (projen), that three-way merge from recorded answers works for files that must live in the repository (copier, cruft), and that structural changes need versioned migrations (Nx). It found no precedent for marked regions inside a file.

This decision amends DEC-0016 (inheritance) and builds on DEC-0015 (distribution) and DEC-0082 (the word preset).

## Decision

1. **A preset may declare `requires`**: the presets it needs, each with a source and a version. Codebase resolves the repository's `extends` and every `requires` into one deterministic order (a required preset comes before the one that requires it; otherwise the order of `extends`), records it in `codebase.lock`, and refuses cycles and incompatible versions.
2. **Merge key by key**: tables merge deeply, lists append, a single value is taken from the last preset in the order, and a removal is always explicit (`!remove`). Two presets that set the same value with no order between them is an error naming both, never a silent last-wins. A repository may drop part of what it inherits with a visible `ignore`, reported by `codebase explain`.
3. **What a preset carries**: kinds and their folders, rules between kinds, the duties required per kind and the adapters and tool versions chosen (like a bill of materials), shared configuration bases, common files, agent instructions, tasks, and migrations. The repository keeps its identity and answers, its own projects, its overrides and the recorded preset versions.
4. **How a preset reaches a repository, in order of preference**:
   1. *reference*: the tool reads a shared config (`"extends": "@forgeron/tsconfig"`), nothing is copied;
   2. *generate*: Codebase renders the file under `.codebase/` (DEC-0072) or, when a tool insists on a root file, writes it marked generated and fails `check` on a manual edit;
   3. *three-way merge*: for files that must live in the repository and that the repository may change (DEC-0014);
   4. *migration*: versioned, for structural changes.
   Marked regions inside a file are kept for `AGENTS.md` only.

5. **What a preset is, and is not.** A preset is shared policy: choices that a group of repositories makes the same way, published under a name and a version, applied and kept current by Codebase. It chooses and imposes; it does not run anything.

   | Not a preset | What it is instead |
   | --- | --- |
   | a tool | a binary pinned in the lock |
   | an adapter | the plug of a tool into a duty, in Codebase's catalogue (DEC-0083) |
   | a duty | a named requirement, defined by Codebase |
   | a rule | a check; a preset may turn rules on and set them |
   | a one-off template | a copy with no link; a preset stays linked and sends updates |
   | a repository's own configuration | what is true of one repository only: its name, its projects, its waivers |
   | shared application code | a published package; a preset may require a project of its kind and pin the dependency, the code lives in its own repository |

   Something belongs in a preset when three answers are yes: it is a choice, not a fact about one repository; at least two repositories share it and must stay aligned; and the preset can say how a change of it reaches them (a merge or a migration). Presets are split by audience, never by tool: `codebase/base` for every repository, `codebase/ts` for TypeScript, `forgeron/org` for one organisation, `forgeron/web-cloudflare` for its TypeScript repositories on Cloudflare. A preset named after one tool (`forgeron/oxlint`) has no audience of its own: it is one line of another preset.

6. **Light and heavy presets.** Five levels, each a preset, composed by `requires`:

   | Level | Example | Carries | Dependencies it imposes |
   | --- | --- | --- | --- |
   | organisation | `forgeron/org` | licence, README frame, SECURITY, agent instructions base, commit and licence rules | none |
   | language | `codebase/ts` | kinds, duties, configuration bases by reference, tool versions | the compiler |
   | platform | `cloudflare/workers` | kind `worker`, its configuration, its rules and tasks | the platform's CLI and types |
   | opinion | `forgeron/db-kysely-d1` | one technical choice: a project kind, its files, rules that enforce the choice, its tasks | the libraries of that choice |
   | stack | `forgeron/web-cloudflare` | almost nothing of its own: it requires the presets of the levels above and sets the overall architecture | those of its presets |

   One opinion per preset, so that a stack can swap one (`forgeron/db-kysely-d1` for `forgeron/db-drizzle-d1`) as a duty swaps an adapter. Each opinion preset has a named owner. A preset distinguishes three holds on a repository:
   - **managed**: what it keeps current for ever (versions, configuration, rules, tasks);
   - **seeded**: starter code written once, which then belongs to the repository and is never updated;
   - **published**: code that must stay aligned across repositories is not in the preset at all but in a package the preset pins.

7. **Limits, for now**: a preset carries no scripts (behaviour is a task or an adapter); it applies to a repository, reaching projects through their kinds, never to one project alone; a preset cannot forbid another, conflicts are found when merging.

## Options set aside

- **Single inheritance**: one parent cannot express a TypeScript preset plus a Cloudflare preset plus an organisation preset.
- **Shapes as presets (only at creation)**: a shape lists layers when a repository is born, but a later change to the way of building does not reach existing repositories.
- **Last-wins everywhere**: conflicts between unrelated presets would pass silently.
- **Two words, layer for a building block and preset for an assembly**: with `requires`, an assembly is a preset with little of its own; one mechanism covers both, and two words would need a border nobody can draw for a block that requires another.
- **One large stack preset with questions** (`db = kysely | drizzle | none`): every combination must be tested inside one preset, and a stack cannot swap one opinion without a new version of the whole.

## Consequences

An organisation can publish `forgeron/ts-cloudflare` requiring `codebase/base`, `codebase/ts` and `forgeron/org`, and a new repository extends one line. `codebase update` moves a repository from one resolved set to the next. The source grammar may need a short form for presets in a repository's subfolder; that is left to the mission.

## Delta

- `+ FEAT-0002` Presets with `requires`: resolved into one order in the lock, merged key by key, unordered conflicts refused, `ignore` visible. Status: proposed.
- `+ CNV-0005` A preset reaches a repository by reference, then generation, then three-way merge, then migration; regions only in `AGENTS.md`.
- `+ CNV-0007` A preset is shared policy split by audience: it chooses and imposes, never runs anything; one opinion per preset; managed, seeded and published code are told apart.
