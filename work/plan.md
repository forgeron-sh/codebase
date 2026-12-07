# Plan

What is active and what comes next. Exactly one delivery is `active`; only `nf-plan` writes this file.

## Initiatives

| Id | Title | Status | Measure: current → target |
| --- | --- | --- | --- |

## Deliveries

| Order | Id | Title | Status |
| --- | --- | --- | --- |
| 1 | DLV-0015 | Capabilities and engines: the contract requires format, lint, static analysis and more, and Codebase installs, runs and reports interchangeable tools | active |
| 2 | DLV-0006 | Remote cache and CI | review |
| 3 | DLV-0018 | Duties and adapters: the model speaks the accepted vocabulary and every tool runs through one certified catalogue | planned |
| 4 | DLV-0019 | Extensions and presets: a repository lists extensions and applies presets to itself and to its projects | planned |
| 5 | DLV-0022 | Work orders: every finding carries a brief and its proof, and `codebase brief` hands them to agents | planned |
| 6 | DLV-0020 | Portable rules and suppressions: `codebase duty switch` says what is kept and moves the rest | planned |
| 7 | DLV-0021 | Guided migrations: a preset's new version brings tasks with proofs, and the lock moves only when every proof holds | planned |
| 8 | DLV-0023 | Release, stage 1: the release configuration lists exactly the publishable projects | planned |
| 9 | DLV-0009 | Fleet: status across the organisation and the update bot | planned |
| 10 | DLV-0013 | Git hooks, secret scanning and repository hygiene: one definition for the laptop and CI | planned |
| 11 | DLV-0014 | Dependency health: licence policy, vulnerability audit and SBOM from the model | planned |
| 12 | DLV-0016 | Editors: the diagnostics of the engines reach editors and language servers through Codebase | planned |
| 13 | DLV-0005 | Public beta | planned |
| 14 | DLV-0007 | Service | planned |
| 15 | DLV-0008 | Sandbox and plugins | planned |
| 16 | DLV-0001 | Codebase v0: the contract, the check and the scaffold, proven on a built example, an online shop | done |
| 17 | DLV-0002 | Update and agent handoff: three-way update, migrations, check-update, and conflicts an agent can finish | done |
| 18 | DLV-0003 | Toolchains and runner, without a cache | done |
| 19 | DLV-0004 | Local cache behind a gate | done |
| 20 | DLV-0010 | CI reporting and observe | done |
| 21 | DLV-0011 | A new repository is usable: tasks, a clear README, a socle, and a contract any machine can replay | done |
| 22 | DLV-0012 | Workflows as a graph: steps with `needs`, `matrix` and `when`, reported like the checks of a pull request | done |
| 23 | DLV-0017 | Long-running tasks: `codebase run api#dev` starts the dev servers, waits for them to be ready and shuts them down cleanly | done |

The deliveries are the former initiatives (INI-nnnn = DLV-nnnn); `design/12-roadmap.md` keeps their reasoning. The open ones follow `design/12-roadmap.md` (§2, then §3.6, then §2); the order between parallel tiers is the owner's to set. The done ones are listed by number.

Set by the owner on 2026-12-06: DLV-0015 is `active` (it holds the work in progress, MIS-0098); DLV-0006 is in `review`, its missions are done and its exit criteria are to be checked by `nf-plan`.

Planned on 2026-12-07 by `nf-plan` from DEC-0082 to DEC-0091 (accepted that day): DLV-0018 to DLV-0023. DLV-0018 starts when DLV-0015 is done, since it moves what DLV-0015 builds; DLV-0019 builds on DLV-0018; DLV-0020, DLV-0021 and DLV-0022 on DLV-0018 or DLV-0019 as each says; DLV-0023 is stage 1 of DEC-0088, the next stages are planned when it is done. Their place before DLV-0009 is a proposal: the order between parallel tiers is the owner's. DLV-0016 loses its MCP server (DEC-0090).
