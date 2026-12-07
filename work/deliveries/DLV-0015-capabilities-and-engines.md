+++
id = "DLV-0015"
title = "Capabilities and engines: the contract requires format, lint, static analysis and more, and Codebase installs, runs and reports interchangeable tools"
justified_by = ["DEC-0071", "DEC-0072", "DEC-0073", "DEC-0012", "DEC-0019", "DEC-0056"]
status = "active"
+++

## Outcome

A kind of project can require capabilities (`format`, `lint`, `typecheck`, `static-analysis`, `test`, `secrets`, `licence`...). `codebase check` reports a project that lacks one. An engine behind a capability is a pinned tool plus an adapter, installed by `codebase setup`, configured from the contract with no tool config file in the repository, run through the workflow graph and the cache, and reported as one standard diagnostic in the terminal, in Markdown, on GitHub and as SARIF. A repository swaps an engine with one line and one reformat commit. The design is `design/19`.

## Why

The owner proposed on 2026-12-05 that every project, package or layer should have a standard hygiene, and that Codebase should supply the tools behind it so that a repository holds no `lefthook.yml` and no static-analysis config, and the tool can be swapped by preference or speed. The pieces exist and are hand-wired for one tool at a time (delegate rules, DEC-0012 and DEC-0033; tool manifests; workflows; the cache). This initiative makes them one model. The hooks (INI-0013) and dependency health (INI-0014) become consumers instead of special cases.

## Entry criteria

INI-0012 done (it is); the cache on by default (it is). DEC-0071 to DEC-0073 accepted (2026-12-05). No dependency on INI-0013.

## Exit criteria

1. A capability and an engine are data in a layer; the Rust layer requires `format`, `lint` and `test` of its libraries and binaries, and `codebase check` on a Rust project without a lint engine reports `capability-missing` (MIS-0093, MIS-0099; the layer's requirements: `format` and `lint` in MIS-0103, `test` in MIS-0104).
2. `rustfmt`, `clippy` and `cargo-nextest` run as engines of `format` and `lint` through `codebase run check`, with their output normalised, cached and reported in every existing output format, with no change to the Rust repository's files (rustfmt MIS-0098, clippy MIS-0103, cargo-nextest MIS-0104).
3. TypeScript runs on `oxlint`, `oxfmt` and `vitest`; two engines of one capability (`format`: `oxfmt` and one other) produce the same diagnostic fields from the same fixture defects, and switching one for the other changes one line of the contract (oxfmt and the second engine MIS-0101; vitest MIS-0104; oxlint MIS-0105).
4. The settings of a capability render to the engine's own config under `.codebase/engines/`, are part of the cache key, and a native escape hatch is visible in `codebase explain engine` (MIS-0100).
5. `codebase fix` applies the edits of engines that give them; `codebase engine switch` reformats in one commit and writes `.git-blame-ignore-revs` (MIS-0102).
6. Every adapter has fixtures run against the real pinned tool in CI on Linux (MIS-0092 on; DEC-0093 replaced "the three systems").

## Effort

About 6 to 8 weeks (estimate), a chain with one fork after MIS-0098.

## Missions (proposed; numbers are identifiers, not an order; the block MIS-0090 to MIS-0109 is reserved for INI-0013 to INI-0016, see INI-0013)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0092 | the diagnostic type `codebase-diagnostic/1` and the parsers (SARIF, cargo JSON, regex, json-path, unified diff) in a pure crate, tested on real tool output | none | T1 |
| MIS-0093 | capability and engine files, `requires_capabilities`, `[capabilities.*]`, merge and resolution, `codebase capabilities` | none | T1 |
| MIS-0098 | an engine runs: adapter to task instances of the graph, cache key with engine, version and config digest, normalised report; `rustfmt` as the first engine of `format` | MIS-0092, MIS-0093 | T1 |
| MIS-0099 | `capability-missing`, the official capability files of the base layer; the rust layer's requirements move to MIS-0100, with its first engines | MIS-0093 | T1 |
| MIS-0100 | config rendering into `.codebase/engines/`, `native` and `native_file`, `codebase explain engine`, with rustfmt as the first renderer | MIS-0098 | T1 |
| MIS-0101 | TypeScript `format`: oxfmt and a second engine (Prettier, else Biome), tool manifests from primary sources, renderers, the one-line swap | MIS-0100 | T1 |
| MIS-0103 | clippy as the engine of `lint`, as data; the rust layer requires `format` and `lint` | MIS-0100 | T1 |
| MIS-0104 | `test`: cargo-nextest (tool manifest) and vitest as engines; the rust and ts kinds require `test` | MIS-0101, MIS-0103 | T1 |
| MIS-0105 | oxlint as the engine of `lint` for TypeScript (tool manifest, parser on the existing fixtures); the ts kinds require `format` and `lint` | MIS-0101 | T1 |
| MIS-0102 | `codebase fix`, `codebase engine switch`, delegates (dependency-cruiser, `no-secrets`) as engines with identical findings, `recommended` engines in the layers | MIS-0104, MIS-0105, MIS-0099 | T1 |

MIS-0092 and MIS-0093 run in parallel, and with MIS-0090 and MIS-0091 of INI-0013. MIS-0098 and MIS-0099 can then run in parallel. After MIS-0100, MIS-0103 and MIS-0101 run one after the other (both regenerate `examples/shop/`); MIS-0104 and MIS-0105 follow MIS-0101.

## Out of scope

A plugin ABI for adapters (INI-0008), the editor and AI surfaces (INI-0016), the hooks (INI-0013), engines whose licence the owner has not accepted (Q-C4), language intelligence.

## Log

- 2026-12-07, nf-plan: DEC-0093 accepted, Linux the only tested platform; exit criterion 6 now reads "on Linux". MIS-0100, MIS-0101 and MIS-0103 done (PRs 94, 98, 99); MIS-0105 and MIS-0106 running.
- 2026-12-07, nf-plan: MIS-0098 done (PR 82 merged). MIS-0100 is split by size: it keeps config rendering and `explain engine`; clippy goes to MIS-0103, cargo-nextest and vitest to MIS-0104, oxlint to MIS-0105 (numbers given by the orchestrator; MIS-0104 and MIS-0105 are not written yet). The vocabulary of DEC-0082 and the catalogue of DEC-0083 come after this delivery, in DLV-0018; `engine switch` here becomes `duty switch` with rules and suppressions in DLV-0020.
- 2026-12-05, MIS-0092 coder: the crate `codebase-diagnostic` (diagnostic type, schema `codebase-diagnostic-1.json`, five parsers, `docs/diagnostics.md`) is built and set `review`; fixtures captured from the real pinned tools; NB-0123.
- 2026-12-05, design thread: DEC-0071 to DEC-0073 accepted by the owner's delegation; MIS-0092 and MIS-0093 written `ready`. TypeScript engines set by the benchmark.
- 2026-12-05, design thread: created as `planned` with `design/19` and DEC-0071 to DEC-0074 `proposed`, at the owner's request.
- 2026-12-05, MIS-0093: the model is in (capability and engine files, `[capabilities.*]`, `requires_capabilities`, resolution by five levels, `codebase capabilities`); in review. MIS-0098 and MIS-0099 can start from it.
- 2026-12-05, MIS-0099: `capability-missing` is built in (CBK-0326, a warning until 2027-03-01), `selectors` of a capability are applied, the base layer 1.5.0 defines `format`, `lint`, `test`; in review. The rust layer's `requires_capabilities` waits for the first engines (MIS-0100), since `examples/shop-rust` must stay strict-clean.
- 2026-12-05, MIS-0098: an engine runs. A required capability whose engine has a `check` table over the project is a task of the plan, keyed by its engine and settings, its output parsed into diagnostics printed after the summary and written in the run JSON; `format` and `rustfmt` are the first official files, and this repository requires `format`. In review. MIS-0100 can build on it.
