+++
id = "DEC-0087"
title = "A preset declares the presets it requires; presets resolve into one order, merge key by key, refuse unordered conflicts, and reach repositories by reference, generation, three-way merge or migration, in that order of preference"
status = "proposed"
kind = "architecture"
gain = "A way of building repositories (a TypeScript monorepo on Cloudflare, for example) can grow and carry its foundations with it, without each repository listing and ordering every layer by hand."
risk = "Dependency resolution between presets adds versions to reconcile and a new class of errors (two presets requiring incompatible versions of a third)."
size = "L"
size_means = "`requires` with resolution into the lock, key-by-key merge rules, conflict detection and the update order; changes to the contract, the lock and `codebase update`."
review_if = "Repositories need `ignore` often, or resolution conflicts appear between presets of the same organisation."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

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

## Options set aside

- **Single inheritance**: one parent cannot express a TypeScript preset plus a Cloudflare preset plus an organisation preset.
- **Shapes as presets (only at creation)**: a shape lists layers when a repository is born, but a later change to the way of building does not reach existing repositories.
- **Last-wins everywhere**: conflicts between unrelated presets would pass silently.

## Consequences

An organisation can publish `forgeron/ts-cloudflare` requiring `codebase/base`, `codebase/ts` and `forgeron/org`, and a new repository extends one line. `codebase update` moves a repository from one resolved set to the next. The source grammar may need a short form for presets in a repository's subfolder; that is left to the mission.

## Delta

- `+ FEAT-0002` Presets with `requires`: resolved into one order in the lock, merged key by key, unordered conflicts refused, `ignore` visible. Status: proposed.
- `+ CNV-0005` A preset reaches a repository by reference, then generation, then three-way merge, then migration; regions only in `AGENTS.md`.
