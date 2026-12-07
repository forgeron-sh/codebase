# Product

What Codebase is, in the words of the product. It changes only through a decision's delta or a question's answer.

## Identity

A repository has a shape: the files it must carry, the kinds of project it holds, who may depend on whom, which licence covers which folder, which toolchains are pinned. Today that shape lives in people's heads and in scripts copied from repository to repository, so it drifts.

Codebase is the contract of a repository. A `codebase.toml` says what the repository must be; Codebase creates it that way, verifies it stays that way, updates it when the standard changes, and, in time, runs its tasks and caches their results with no other tool installed. It works the same for TypeScript, Rust, Python, Go and whatever comes next.

It succeeds when a new repository is born conformant in one command, when a drifting one says exactly what is wrong and how to fix it, and when a fleet of repositories can be kept on one standard without anyone copying files by hand.

## Glossary

| Id | Term | Meaning |
| --- | --- | --- |
| TRM-0001 | duty | What a project must guarantee, named without a tool (DEC-0082). |
| TRM-0002 | contract (of a duty) | The inputs, modes, invariants and result kind of a duty, testable against any adapter (DEC-0082). |
| TRM-0003 | adapter | Data that plugs a tool into a duty's contract, certified by fixtures (DEC-0082, DEC-0083). |
| TRM-0004 | tool | A binary at an exact version, verified by the lock (DEC-0082). |
| TRM-0005 | result | The normalised output of a duty, one form per family (DEC-0082, DEC-0084). |
| TRM-0006 | policy | Severity, blocking, speed class and waivers applied to results (DEC-0082). |
| TRM-0007 | preset | A named, versioned selection that applies building blocks, to a repository (repository preset) or to projects (project preset) (DEC-0082, DEC-0091). |
| TRM-0008 | repository | The whole, described by one `codebase.toml`; never called a project (DEC-0082). |
| TRM-0009 | project | A part of a repository with a kind, a folder and a manifest (DEC-0082). |
| TRM-0010 | kind | The sort of a project, provided by an extension and given by a project preset (DEC-0082, DEC-0091). |
| TRM-0011 | extension | A versioned unit that provides kinds, rules, duties, adapters, presets and migrations, and turns nothing on (DEC-0091). |

## Features

| Id | Feature | Status |
| --- | --- | --- |
| FEAT-0001 | `codebase duty switch <duty> <tool> [--dry-run]`: reports settings, rules and suppressions kept, approximated and lost, then switches in one commit (DEC-0085) | planned |
| FEAT-0002 | Presets with `requires`: resolved into one order in the lock, merged key by key, unordered conflicts refused, `ignore` visible (DEC-0087) | planned |
| FEAT-0003 | `codebase release plan | prepare | tag`: versions from commits and the project graph, notes from commits and deliveries, release pull request, tags and forge release through adapters; publishing stays a task (DEC-0088) | planned |
| FEAT-0004 | Guided migrations: mechanical steps, tasks with proofs and human sign-offs; `codebase update --continue` and `--sign`; the lock moves only when every proof holds (DEC-0089) | planned |
| FEAT-0005 | Work orders: every finding and migration task carries a brief with its proof; `codebase brief [--fleet]` (DEC-0090) | planned |
| FEAT-0006 | `[extensions]`, repository `presets` and per-project `presets` in the contract; `codebase explain <path>` shows what applies to a project and from where (DEC-0091) | planned |
