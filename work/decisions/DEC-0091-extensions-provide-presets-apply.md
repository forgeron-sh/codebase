+++
id = "DEC-0091"
title = "Extensions provide building blocks, presets apply them to a repository or to a project, and rules work at three levels: project, repository and fleet"
status = "accepted"
kind = "architecture"
gain = "An organisation publishes its kinds, rules, adapters and presets without depending on Codebase's releases; a project combines a language and a platform (`ts/app` and `cloudflare/worker`) without a kind for every pair."
risk = "One more notion (extension) and namespaced kinds; third-party adapters widen what Codebase must certify; per-project presets add a resolution step per project."
size = "L"
size_means = "The extension format and its resolution into the lock, namespaced kinds, per-project presets, and the split of today's layers into extensions and presets; the fleet level of rules comes later, with the fleet work."
review_if = "Most extensions ship exactly one preset and nothing else (the split adds nothing), or per-project presets conflict often within one repository."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

The owner proposed on 2026-12-07 that Codebase import a number of extensions, each bringing its rules and presets; that presets and rules be usable on a project; and that other rules work on the repository, either for every repository or between projects (for example, no import of an app by an app, or by a package).

The decisions of this pull request mix what is available with what is applied: DEC-0087 lets a preset both declare kinds and rules and turn them on, and limits a preset to the whole repository; DEC-0083 keeps every adapter in one catalogue of Codebase. ESLint separates the two: a plugin provides rules and turns none on, a shared config selects and turns them on, and the repository's config applies configs per folder. RES-0003 found the same split in other systems (Renovate presets that extend each other, Gradle convention plugins applied per subproject, devcontainer Features installed per container).

This decision amends DEC-0082 (adds *extension*, gives *preset* two scopes), DEC-0083 (who may ship adapters) and DEC-0087 (presets turn on, extensions provide; the per-repository limit is lifted).

## Decision

1. **Extension**: a versioned unit, fetched like a preset today (DEC-0015) and recorded in `codebase.lock`, that *provides* building blocks and turns nothing on: kinds, rules (with their fixtures), duties, adapters (with their fixtures), presets, migrations. An extension may require other extensions. Codebase ships official extensions (`base`, `ts`, `rust`…); an organisation publishes its own (`forgeron`, `cloudflare`).
2. **Names are namespaced** by the extension: `ts/app`, `ts/package`, `rust/crate`, `cloudflare/worker`; rules and presets likewise (`ts/apps-are-leaves`, `forgeron/org`).
3. **Presets apply, at two scopes**:
   - a **repository preset** applies to the whole repository: files, rules between projects, duties and choices common to all projects;
   - a **project preset** applies to the projects it is given to; a project's presets are listed in the contract by folder pattern or by project, and compose (`apps/gateway` takes `ts/app` and `cloudflare/worker`). A project's kind is that of its first project preset that declares one; a second kind is an error.
   The merge rules of DEC-0087 hold at both scopes; project presets apply after repository presets, and the project's own settings last.
4. **Rules work at three levels**:
   - **project**: inside one project (imports between its files, its own files); done through a duty such as `boundaries`, delegated to a tool (`design/00`);
   - **repository**: between the projects of one repository and on the repository's files (`[[deps.rule]]` on the graph of projects, selectors by kind, tag, path or name; files rules); done by Codebase. A rule for every repository is a repository rule placed in a preset that every repository extends, `locked` if it must stay;
   - **fleet**: between repositories (one version of a shared package across the fleet, no repository depending on another's app); done by Codebase on the fleet model, planned with the fleet work (`design/09`), not before.
5. **Adapters from extensions are certified like Codebase's own** (amends DEC-0083): Codebase runs their fixtures against the pinned tool and refuses an adapter without fixtures or outside its certified range. Codebase's official extensions remain the default source of adapters.
6. **The contract** gains `[extensions]` (name to source), `presets` (repository presets) and `[projects."<pattern>"] presets` (project presets). Today's `extends` and layers migrate into extensions plus presets: each official layer becomes an extension that ships one preset of the same name, so a repository's meaning is unchanged by the migration.

## Options set aside

- **Presets that both provide and apply (DEC-0087 as written)**: an organisation that wants a rule without a preset's other choices must copy it; a preset cannot be applied to one project.
- **One kind per combination** (`ts-worker`, `rust-worker`, `ts-site-cloudflare`): the number of kinds grows with every language and platform.
- **Only Codebase ships adapters (DEC-0083 as written)**: an organisation's tool waits for a Codebase release.

## Consequences

A Cloudflare extension ships `cloudflare/worker` (a project preset with its kind, files, rules, duties and tasks), its rules and the `wrangler` adapter, and requires the `ts` extension. A repository mixes TypeScript, Rust and Cloudflare projects by listing extensions and giving each folder its presets. `codebase explain <path>` must show, for one project, which extensions, presets, rules and adapters apply and from where. The migration of today's layers is one mission with a generated diff per repository.

## Delta

- `+ TRM-0011` extension: a versioned unit that provides kinds, rules, duties, adapters, presets and migrations, and turns nothing on.
- `~ TRM-0007` preset: a named, versioned selection that applies building blocks, to a repository (repository preset) or to projects (project preset).
- `+ CNV-0011` Names of kinds, rules and presets are namespaced by their extension (`ts/app`).
- `+ CNV-0012` Rules work at three levels: project (through a duty, delegated), repository (Codebase, on the graph of projects and the files), fleet (Codebase, on the fleet model, later).
- `+ FEAT-0006` `[extensions]`, repository `presets` and per-project `presets` in the contract; `codebase explain <path>` shows what applies to a project and from where. Status: proposed.
