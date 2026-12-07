+++
id = "DEC-0083"
title = "Every duty runs through an adapter of a catalogue certified by Codebase; Codebase's own implementations are first-party adapters, written one by one when they beat the tool"
status = "accepted"
kind = "architecture"
gain = "One mechanism for every duty, whether Codebase or a third-party tool does the work; a first-party implementation replaces a tool by passing the same contract tests, never by a rewrite of the model."
risk = "Codebase owns the upkeep of a catalogue of adapters across tool versions; a first-party adapter can be started for the pride of it rather than because it is better."
size = "L"
size_means = "The catalogue, its certification by fixtures and the move of the existing adapters out of the layers: several missions; each later first-party adapter is its own mission."
review_if = "An adapter breaks on a tool release more than once a quarter, or a first-party adapter is proposed without a measured gain over the tool."
from = "human"
superseded_by = ""
amended_by = ["DEC-0091"]
+++

## Context

The owner accepted this decision on 2026-12-07.

DEC-0071 puts engines in layers (`layers/rust/engines/rustfmt.toml`), so each layer author writes and certifies its own. The owner asked on 2026-12-07 whether Codebase should rewrite tools (release-please first), use them as engines, or treat everything as an engine and grow its own implementations over time. RES-0001 found that the systems which describe tools as data (Trunk, qlty, MegaLinter) keep one central catalogue, and that their pinned versions drift apart (the same linter pinned at three versions by three catalogues on one day), so the repository must own its pins. RES-0004 found that the part of release-please a Forgeron repository uses is about 8,800 lines and its tests 31,500: a rewrite is possible, but its value is in the edge cases, not in the code.

Some duties are already done by Codebase itself (`commit-msg`, `git-hygiene`, `conformance`): `design/19` §2 treats Codebase as their engine.

This decision amends DEC-0071 on where engines live.

## Decision

1. **Everything is an adapter.** Every duty, and every release step of DEC-0088, runs through an adapter that meets the duty's contract. Codebase calls no tool, and none of its own code, by another path.
2. **One catalogue, owned by Codebase.** The adapters live in a catalogue versioned with Codebase (`adapters/<tool>.toml`), each certified by fixtures (a defect in, the expected normalised result out) against a declared range of tool versions, on the platforms the tool supports. A preset or a repository chooses an adapter and pins the tool; it does not write adapters, except under a local escape hatch (`adapter_file`) that `codebase explain` reports.
3. **First-party adapters.** When Codebase implements a duty itself, it ships as an adapter named `codebase` for that duty, certified by the same fixtures as the tools it may replace. It becomes the default of a duty only when it passes the contract tests and a bench (`nf-bench`) measures a gain on real repositories (speed, fewer files in the repository, information the tool cannot have).
4. **The order of work** is: run the tool through an adapter first; write a first-party adapter later, one duty at a time, when the model gives Codebase an edge the tool lacks. Release planning (DEC-0088) is the first expected case; formatters and linters are not candidates.

## Options set aside

- **Rewrite the tools Codebase relies on**: the edge cases are the value (RES-0004), and `design/01` §3 keeps Codebase out of linting, formatting and scanning.
- **Adapters inside presets (DEC-0071 as written)**: every preset author certifies the same tool again, and a fix to an adapter waits for each preset's release.
- **Adapters as code (WASM plugins)**: `design/19` §4 already defers it until three requests; data covers the tools surveyed.

## Consequences

`layers/*/engines/` and `layers/base/capabilities/` move to the catalogue, with their fixtures; the presets keep only choices and pins. `codebase duties` shows, for each duty of each project, the adapter, its certified range and whether the pinned tool is inside it. A new tool is one adapter and its fixtures, in one mission.

## Delta

- `+ CNV-0001` A duty runs only through a certified adapter of the catalogue; a first-party implementation is an adapter named `codebase`, default only after the contract tests and a bench.
- `+ CMP-0001` The adapter catalogue: `adapters/`, with fixtures and certified version ranges, versioned with Codebase.
