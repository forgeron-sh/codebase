# Plan

What is active and what comes next. One delivery is `active`.

## Initiatives

| Id | Title | Status | Measure: current → target |
| --- | --- | --- | --- |

## Deliveries

| Order | Id | Title | Status | Serves |
| --- | --- | --- | --- | --- |
| 1 | DLV-0001 | Codebase v0: the contract, the check and the scaffold, proven on a built example, an online shop | done |  |
| 2 | DLV-0002 | Update and agent handoff: three-way update, migrations, check-update, and conflicts an agent can finish | done |  |
| 3 | DLV-0003 | Toolchains and runner, without a cache | done |  |
| 4 | DLV-0010 | CI reporting and observe | done |  |
| 5 | DLV-0011 | A new repository is usable: tasks, a clear README, a socle, and a contract any machine can replay | done |  |
| 6 | DLV-0012 | Workflows as a graph: steps with `needs`, `matrix` and `when`, reported like the checks of a pull request | done |  |
| 7 | DLV-0004 | Local cache behind a gate | done |  |
| 8 | DLV-0006 | Remote cache and CI | active |  |
| 9 | DLV-0009 | Fleet: status across the organisation and the update bot | planned |  |
| 10 | DLV-0015 | Capabilities and engines: the contract requires format, lint, static analysis and more, and Codebase installs, runs and reports interchangeable tools | planned |  |
| 11 | DLV-0013 | Git hooks, secret scanning and repository hygiene: one definition for the laptop and CI | planned |  |
| 12 | DLV-0014 | Dependency health: licence policy, vulnerability audit and SBOM from the model | planned |  |
| 13 | DLV-0016 | Editors and agents: the diagnostics of the engines reach MCP clients, editors and language servers through Codebase | planned |  |
| 14 | DLV-0005 | Public beta | planned |  |
| 15 | DLV-0007 | Service | planned |  |
| 16 | DLV-0008 | Sandbox and plugins | planned |  |

The deliveries are the former initiatives of `design/12-roadmap.md` (INI-nnnn = DLV-nnnn), which keeps the reasoning, the entry criteria and the efforts. The done ones are listed in the order they ran. The open ones follow `design/12-roadmap.md`: DLV-0006 and DLV-0009 first (§2), then DLV-0015, DLV-0013, DLV-0014 and DLV-0016 in the order of §3.6 (which says they do not displace DLV-0006 or DLV-0009 unless the owner says so), then DLV-0005, DLV-0007 and DLV-0008 as in §2. The order between parallel tiers is the owner's to set.

DLV-0006 keeps the `active` status it had as INI-0006, but its two missions (MIS-0069, MIS-0070) are done, while the missions in `review` belong to DLV-0009 (MIS-0064), DLV-0013 (MIS-0091) and DLV-0015 (MIS-0092, MIS-0093), still `planned`. Which delivery is active is for the owner to confirm.
