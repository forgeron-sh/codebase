+++
id = "DEC-0082"
title = "The model is named with seven words (duty, contract, adapter, tool, result, policy, preset) and three for structure (repository, project, kind)"
status = "accepted"
kind = "product"
gain = "One word per concept, each one understood outside Codebase; the side that is required (duty) is no longer confused with the side that provides it (adapter and tool)."
risk = "Renaming accepted terms (capability, engine, layer) costs documentation, schema and code changes, and readers of older decisions meet two vocabularies."
size = "M"
size_means = "A rename across docs, schemas, error messages and the layer files, done by one mission with aliases kept for one release; no change of behaviour."
review_if = "Users or agents keep using the old words after a release, or a new concept appears that none of the seven covers."
from = "human"
superseded_by = ""
amended_by = ["DEC-0091"]
+++

## Context

The owner accepted this decision on 2026-12-07.

DEC-0071 named a project's duty a *capability* and the tool behind it an *engine*; DEC-0015 and DEC-0016 name the unit of shared policy a *layer*. The owner asked on 2026-12-07 for the best universal model, starting from Codebase's goal alone (`design/01` §1) rather than from what is built. The survey of RES-0001 (about twenty systems) and RES-0003 found that the systems converge on the same stages but use their words in conflicting senses: *plugin* has three meanings, *backend* two, *check* means typecheck in Pants and any check elsewhere; *preset* (Renovate, Nx) is the most widely understood name for a named bundle that a repository extends; *template* means copied once; *layer* has no precedent.

In the same conversation the owner chose *preset* over *layer* and kept *project* for the parts of a repository, after weighing *component* (rejected: in a TypeScript and React repository it already means a user-interface component, and `packages/ui` is full of them). The same conversation used "project" for a whole repository and for one of its apps, which is the ambiguity the structure words below remove.

This decision amends DEC-0071 (its terms) and the vocabulary of DEC-0015 and DEC-0016; it changes none of their mechanisms.

## Decision

Codebase uses seven words, in code, docs, schemas and messages:

| Word | Meaning | Replaces |
| --- | --- | --- |
| **duty** | what a project must guarantee, named without a tool: `format`, `lint`, `typecheck`, `test`, `secrets`, `licences`… | capability |
| **contract** | the common form of a duty: its inputs, modes (`check`, `fix`), invariants (a formatter is idempotent) and result kind; testable | (implicit) |
| **adapter** | data that plugs one tool into a duty's contract: command per mode and per tool version, output parser, config renderer, rule map | engine (the file) |
| **tool** | a binary at an exact version, verified by the lock and installed in the machine store | toolchain entry, engine (the program) |
| **result** | the normalised output of a duty, one form per family of duties (DEC-0084) | diagnostic (as the only form) |
| **policy** | what is done with a result: severity, blocking or not, speed class for hooks, waivers | levels, waivers |
| **preset** | a named, versioned way of building repositories that a repository extends (DEC-0087) | layer |

Three words name the structure, and they are never swapped:

| Word | Meaning |
| --- | --- |
| **repository** | the whole, described by one `codebase.toml`; never called a project |
| **project** | a part of a repository with a kind, a folder and a manifest: an app, a package, a crate, a worker, a template |
| **kind** | the sort of a project, declared by a preset (`app`, `package`, `crate`, `worker`…) |

Docs, messages and agent guides write "a Cloudflare repository", never "a Cloudflare project". An export to a catalogue such as Backstage may translate a project into that catalogue's own word (a Backstage *Component*) at the boundary; the model keeps *project*.

Tasks and workflows keep their names: they run what is not a duty (`dev`, `build`, `deploy`, `publish`). The rename keeps the old keys as accepted aliases for one minor release, with a warning naming the new key.

## Options set aside

- **Keep capability, engine and layer**: they are already written in decisions, schemas and code. Set aside because *capability* reads as what a tool can do, the reverse of what the contract requires, and *layer* has no precedent; the cost of renaming grows with every release.
- **Use "check" for duties**: too overloaded (Pants' typecheck goal, `codebase check`, GitHub check runs).
- **Use "feature" for presets** (devcontainer): a feature there is one installable unit with dependencies, closer to an adapter plus a tool than to a way of building a repository.

## Consequences

The contract, the schemas (`schema/codebase-capability-1.json`, `schema/codebase-engine-1.json`) and `docs/capabilities.md` get new names in a new schema version; the commands follow (`codebase duties`, `codebase explain duty`). DEC-0083 to DEC-0088 are written in these words. Older decisions are not edited.

## Delta

- `+ TRM-0001` duty: what a project must guarantee, named without a tool.
- `+ TRM-0002` contract (of a duty): inputs, modes, invariants and result kind of a duty, testable against any adapter.
- `+ TRM-0003` adapter: data that plugs a tool into a duty's contract.
- `+ TRM-0004` tool: a binary at an exact version, verified by the lock.
- `+ TRM-0005` result: the normalised output of a duty, one form per family.
- `+ TRM-0006` policy: severity, blocking, speed class and waivers applied to results.
- `+ TRM-0007` preset: a named, versioned way of building repositories that a repository extends.
- `+ TRM-0008` repository: the whole, described by one `codebase.toml`; never called a project.
- `+ TRM-0009` project: a part of a repository with a kind, a folder and a manifest.
- `+ TRM-0010` kind: the sort of a project, declared by a preset.
