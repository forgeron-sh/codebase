+++
id = "INI-0015"
title = "Capabilities and engines: the contract requires format, lint, static analysis and more, and Codebase installs, runs and reports interchangeable tools"
justified_by = ["DEC-0071", "DEC-0072", "DEC-0073", "DEC-0012", "DEC-0019", "DEC-0056"]
status = "planned"
+++

## Outcome

A kind of project can require capabilities (`format`, `lint`, `typecheck`, `static-analysis`, `test`, `secrets`, `licence`...). `codebase check` reports a project that lacks one. An engine behind a capability is a pinned tool plus an adapter, installed by `codebase setup`, configured from the contract with no tool config file in the repository, run through the workflow graph and the cache, and reported as one standard diagnostic in the terminal, in Markdown, on GitHub and as SARIF. A repository swaps an engine with one line and one reformat commit. The design is `design/19`.

## Why

The owner proposed on 2026-12-05 that every project, package or layer should have a standard hygiene, and that Codebase should supply the tools behind it so that a repository holds no `lefthook.yml` and no static-analysis config, and the tool can be swapped by preference or speed. The pieces exist and are hand-wired for one tool at a time (delegate rules, DEC-0012 and DEC-0033; tool manifests; workflows; the cache). This initiative makes them one model. The hooks (INI-0013) and dependency health (INI-0014) become consumers instead of special cases.

## Entry criteria

INI-0012 done (it is); the cache on by default (it is). DEC-0071 to DEC-0073 accepted (2026-12-05). No dependency on INI-0013.

## Exit criteria

1. A capability and an engine are data in a layer; the Rust layer requires `format`, `lint` and `test` of its libraries and binaries, and `codebase check` on a Rust project without a lint engine reports `capability-missing` (MIS-0079, MIS-0081).
2. `rustfmt`, `clippy` and `cargo-nextest` run as engines of `format` and `lint` through `codebase run check`, with their output normalised, cached and reported in every existing output format, with no change to the Rust repository's files (MIS-0080, MIS-0082).
3. TypeScript runs on `oxlint`, `oxfmt` and `vitest`; two engines of one capability (`format`: `oxfmt` and one other) produce the same diagnostic fields from the same fixture defects, and switching one for the other changes one line of the contract (MIS-0083).
4. The settings of a capability render to the engine's own config under `.codebase/engines/`, are part of the cache key, and a native escape hatch is visible in `codebase explain engine` (MIS-0082).
5. `codebase fix` applies the edits of engines that give them; `codebase engine switch` reformats in one commit and writes `.git-blame-ignore-revs` (MIS-0084).
6. Every adapter has fixtures run against the real pinned tool in CI on the three systems (MIS-0078 on).

## Effort

About 6 to 8 weeks (estimate), a chain with one fork after MIS-0080.

## Missions (proposed; numbers are identifiers, not an order, and are to be re-checked on `main` before the contracts are written)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0078 | the diagnostic type `codebase-diagnostic/1` and the parsers (SARIF, cargo JSON, regex, json-path, unified diff) in a pure crate, tested on real tool output | none | T1 |
| MIS-0079 | capability and engine files, `requires_capabilities`, `[capabilities.*]`, merge and resolution, `codebase capabilities` | none | T1 |
| MIS-0080 | an engine runs: adapter to task instances of the graph, cache key with engine, version and config digest, normalised report; `rustfmt` as the first engine of `format` | MIS-0078, MIS-0079 | T1 |
| MIS-0081 | `capability-missing`, the official capability files, the base and rust layers' requirements | MIS-0079 | T1 |
| MIS-0082 | config rendering into `.codebase/engines/`, `native` and `native_file`, `codebase explain engine`; `clippy` and `cargo-nextest` as engines | MIS-0080 | T1 |
| MIS-0083 | TypeScript engines, chosen by the benchmark of `design/19` section 12: `oxlint` (`lint`), `oxfmt` (`format`), `vitest` (`test`); tool manifests from primary sources | MIS-0082 | T1 |
| MIS-0084 | `codebase fix`, `codebase engine switch`, delegates (dependency-cruiser, `no-secrets`) as engines with identical findings, `recommended` engines in the layers | MIS-0083, MIS-0081 | T1 |

MIS-0078 and MIS-0079 run in parallel, and with MIS-0068 and MIS-0071 of INI-0013. MIS-0080 and MIS-0081 can then run in parallel.

## Out of scope

A plugin ABI for adapters (INI-0008), the editor and AI surfaces (INI-0016), the hooks (INI-0013), engines whose licence the owner has not accepted (Q-C4), language intelligence.

## Log

- 2026-12-05, design thread: DEC-0071 to DEC-0073 accepted by the owner's delegation; MIS-0078 and MIS-0079 written `ready`. TypeScript engines set by the benchmark.
- 2026-12-05, design thread: created as `planned` with `design/19` and DEC-0071 to DEC-0074 `proposed`, at the owner's request.
