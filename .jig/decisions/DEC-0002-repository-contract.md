+++
id = "DEC-0002"
title = "Codebase is the contract of a repository, not a build system"
kind = "product"
supersedes = []
enforced_by = []
advisory = true
affects = ["INI-0001"]
+++

## Choice and reasons

Codebase forms a repository (`new`, `add`), certifies it (`check`, a workspace lint, not a code lint), evolves it (`update`, `status` across an organisation) and, as a later tier, executes its tasks. The gap in the market is conformance, update and fleet view, not execution (research in `research/codebase-landscape.md`). Roles, not languages, organise a monorepo: `apps/`, `packages/`, `tools/`; the language is a property of a project.

## Consequences

The contract is designed first. It must carry inputs, outputs, env, deps, tags and the toolchain of each project from day one, so that execution can be added without changing it. A repository that does not use Codebase keeps working: it certifies, it does not block.
