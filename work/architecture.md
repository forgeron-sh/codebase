# Architecture

How the product is built, as it is now. Optional: fill a section when it starts to matter. It changes through a decision's delta, in the same pull request.

## Components

| Id | Component | Role | Where |
| --- | --- | --- | --- |
| CMP-0001 | Adapter catalogue | The certified adapters of Codebase's official extensions, with fixtures and certified version ranges; adapters of other extensions are certified the same way (DEC-0083, DEC-0091) | `adapters/` (planned) |

## Conventions

| Id | Convention | Why |
| --- | --- | --- |
| CNV-0001 | A duty runs only through a certified adapter; a first-party implementation is an adapter named `codebase`, default only after the contract tests and a bench | One mechanism for every duty, and a measured reason to replace a tool (DEC-0083) |
| CNV-0002 | A duty belongs to one of five families (code, project, architecture, supply chain, repository); its adapters produce that family's result form | Results stay the same when the tool changes (DEC-0084) |
| CNV-0003 | Rules are named `<vocabulary>:<id>` in the vocabulary of the family's incumbent (eslint, ruff, clippy, cwe); Codebase invents no rule names | The only rule portability that exists in practice (DEC-0085) |
| CNV-0004 | Short-lived suppressions use the incumbent's inline syntax where the tool honours it; lasting waivers live in the contract with a Codebase fingerprint, reason, owner and expiry | Suppressions survive a change of tool (DEC-0086) |
| CNV-0005 | A preset reaches a repository by reference, then generation, then three-way merge, then migration; regions only in `AGENTS.md` | The cheapest update that stays honest (DEC-0087) |
| CNV-0006 | Codebase never publishes to a registry or deploys: those are tasks of a workflow | Irreversible actions keep their own tools and credentials (DEC-0088) |
| CNV-0007 | A preset is shared policy split by audience: it chooses and imposes, never runs anything; one opinion per preset; managed, seeded and published code are told apart | Presets stay small and swappable (DEC-0087) |
| CNV-0008 | Every guided task of a migration has a proof that Codebase checks; a task without one is refused | An agent's word is not a proof (DEC-0089) |
| CNV-0009 | Agents produce, Codebase proves: verdicts, versions, the lock, decisions, publishing and deploying are never decided by a model | Reproducible, offline verdicts that repository content cannot talk round (DEC-0090) |
| CNV-0010 | The CLI with `--json` and the guides under `.codebase/` is the agent interface; no MCP server | One interface for people and agents (DEC-0090) |
| CNV-0011 | Names of kinds, rules and presets are namespaced by their extension (`ts/app`) | Extensions from different owners do not collide (DEC-0091) |
| CNV-0012 | Rules work at three levels: project (through a duty, delegated), repository (Codebase, on the graph of projects and the files), fleet (Codebase, on the fleet model, later) | Each rule is checked where its facts live (DEC-0091) |
| CNV-0013 | Linux (x64, glibc) is the only platform tested and supported; macOS and Windows are out of scope, and portable code already there is kept | Development environments and agents run on Linux (DEC-0093) |

## Pitfalls

| Id | Pitfall | How to avoid it |
| --- | --- | --- |
| TRP-0001 | A tool's own fingerprints do not survive a change of tool | Baselines and waivers use Codebase's fingerprint (DEC-0086) |

## Libraries and tools

| Name | Ring | Why |
| --- | --- | --- |
| SARIF 2.1.0 | adopt | Exchange format of diagnostics (DEC-0084) |
| JUnit XML | adopt | Exchange format of test reports (DEC-0084) |
| CTRF | assess | Test reports (DEC-0084) |
| lcov | assess | Coverage (DEC-0084) |
| OSV schema | assess | Vulnerabilities (DEC-0084) |
| CycloneDX | assess | SBOM (DEC-0084) |

Ring: `adopt`, `trial`, `assess`, `hold`.
