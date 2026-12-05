+++
id = "MIS-0093"
title = "The contract and the layers can declare capabilities, requirements and engine adapters as data, resolved per project and listed by `codebase capabilities`, with nothing run"
initiative = "INI-0015"
status = "review"
depends_on = []
decided = ["DEC-0071", "DEC-0072", "DEC-0016", "DEC-0017", "DEC-0019", "DEC-0065"]
touches = ["crates/codebase-contract/", "crates/codebase-template/", "crates/codebase/src/capabilities.rs", "crates/codebase/src/main.rs", "crates/codebase/src/layers.rs", "crates/codebase/src/extends.rs", "crates/codebase/tests/", "schema/", "docs/capabilities.md", "docs/cli.md", "tests/", "design/19-capabilities-and-engines.md", "work/initiatives/INI-0015-capabilities-and-engines.md", "work/notebook/", "work/runs/MIS-0093/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A layer can carry `capabilities/<name>.toml` (what a capability is) and `engines/<name>.toml` (an engine adapter: which tool manifest, which capabilities it provides, command templates per mode, file selection, parser name, config renderer name, speed class, certified version range). A kind can say `requires_capabilities`, and `codebase.toml` can say `[capabilities.<name>]` (engine, preferences, settings, `native`, `native_file`, waivers). Everything is parsed, validated with unknown-key errors, merged across layers, and resolved per project. `codebase capabilities [--json]` prints, for each project, the required capabilities and the engine each one resolves to. No tool is installed or run.

## Why

DEC-0071 and DEC-0072 (accepted 2026-12-05) make capabilities and engines data in layers. The runner (MIS-0098), the missing-capability rule (MIS-0099) and the engines (MIS-0098, MIS-0100, MIS-0101) all read this model, so it comes first, and it needs no engine to exist: the tests use fixture layers. It runs in parallel with MIS-0092 (the diagnostic type), which it does not use.

## Constraints

- Capability file (`schema = 1`): `name`, `description`, `scope` (`files`, `project`, `repository`), `modes` (a subset of `check`, `fix`), `selectors` (project selectors, DEC-0009 syntax), `speed` (`fast`, `normal`, `slow`, `network`), `result` (`diagnostics`, `diagnostics+edits`, `verdict`). Engine file (`schema = 1`): `engine`, `provides` (capability names), `tool` (the name of a tool manifest of `docs/tools.md`, resolved only by name here, not fetched), `selects` (globs), `speed`, per `provides` entry and mode a table with `run` (a command template with `{files}`, `{project}`, `{config}` placeholders, validated: unknown placeholder is an error), `files` (`project`, `staged`, `staged-or-project`), `parse` (a parser name, validated against the list `sarif`, `cargo-json`, `regex`, `json-path`, `unified-diff`, plus the options table that parser needs), an optional `[config] render = "<name>"` and the `certified = { min, max }` version range. The templates are text: this mission never runs them.
- Contract: `[capabilities.<name>]` with `engine` (a name, a list is refused for now: Q-C2 recommends one engine per capability), `prefer` (`fast` or `thorough`), `settings` (a free table: the common vocabulary is defined by each capability file in a later mission, here it is carried and merged), `native` (a free table) and `native_file` (a path), and per project `[project."x".capabilities.<name>] = { waive = "...", expires = "YYYY-MM-DD", owner = "@..." }` with the waiver rules of DEC-0017 (an expiry, at most the policy's maximum, an owner). Kinds get `requires_capabilities = [names]`. A capability name that no layer defines is an error naming the closest known one (`suggest.rs`). `engine = "recommended"` is accepted and resolves to the `recommended_engine` that the capability file may name (the layers fill it later).
- Merging follows DEC-0016: later layers override earlier ones by key, a locked table cannot be overridden (CBK-0121 as for rules). Resolution order for a project's engine for a capability: the project's own table, its kind, the repository, the layers in `extends` order, then the capability's `recommended_engine`. The result also says which level decided, for `codebase capabilities`.
- `codebase capabilities [--project <id>] [--json]`: one line per required capability per project (`project  capability  engine  decided by  status`) where `status` is `ok`, `no engine`, `waived until <date>` or `engine does not provide it`; `--json` is `codebase-capabilities/1` with a committed schema. Exit 0 always for a resolvable contract, 2 when the contract is invalid. It reads the model and the contract; it does not need the tools installed and prints nothing about whether they are.
- New codes continue the contract's error family and are listed once in `docs/capabilities.md`; the schema `schema/codebase-1.json` and the two new file schemas (`codebase-capability-1.json`, `codebase-engine-1.json`) are generated and kept in step by tests.
- Fixture layers under `tests/` only (a `fixture-caps` layer with two capabilities and two engines for one of them); the official layers get no capability here (MIS-0099). Library rules of `AGENTS.md`; no new dependency.

## Out of scope

The `capability-missing` rule (MIS-0099), running an engine, rendering config, the diagnostic type (MIS-0092), cache keys, installing tools, official capability and engine files, a list of engines per capability, hooks.

## Context

`design/19` sections 2, 3, 4 and 5; DEC-0071, DEC-0072; `docs/tools.md` (manifests), `crates/codebase-contract/src/{schema,merge,validate,suggest,workflow}.rs`, `crates/codebase/src/{layers,extends}.rs` (how layers contribute files and rules), MIS-0035 and MIS-0036 (a contract problem found after the merge of `extends` is reported by one function for every command), `docs/cli.md` (the exit-code conventions), `layers/base/layer.toml`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | capability and engine files parse and validate | `cargo nextest run -p codebase-contract --test capabilities --test json_schema`: valid and invalid forms of both files (unknown key, unknown placeholder, unknown parser, a `provides` that names no capability, a mode the capability does not allow), the two schemas in step |
| J2 | the contract sections and requirements | `cargo nextest run -p codebase-contract --test capabilities`: `[capabilities.*]`, `requires_capabilities`, per-project waivers with DEC-0017 rules (missing expiry, past expiry, over the maximum, no owner), a name that no layer defines is an error with a suggestion, the schema `codebase-1.json` in step |
| J3 | layers merge and resolution | `cargo nextest run -p codebase --test capabilities_cli`: two fixture layers plus a repository contract give the resolution order of the Constraints (each of the five levels decides in one test), a locked table is not overridable (CBK-0121), `engine = "recommended"` resolves, a problem found only after the merge is reported by the same function as other contract errors and exits 2 |
| J4 | `codebase capabilities` | the same binary: the table and `--json` on a fixture repository with three projects (ok, no engine, waived, engine does not provide it), `--project` filter, golden JSON validated against `schema/codebase-capabilities-1.json`; `docs/capabilities.md` and `docs/cli.md` written; `codebase check --strict` on this repository exits 0 |

## Stop when

- The merge of `extends` cannot carry a new file kind (`capabilities/`, `engines/`) without a change to the layer format of DEC-0015: record what is missing, stop.
- A contract that works today fails to parse with the new keys: record it, stop (every golden of an existing contract must stay byte for byte).

## Log

- 2026-12-05, coder: J1 to J4 done on `claude/project-thread-y698cf` (PR 78). Contract crate: capability and engine files, `[capabilities.*]`, `requires_capabilities`, waivers, `resolve`; binary: `codebase capabilities`, layer files merged in `extends::load_full`. Layers set an engine through a contract fragment; the last layer of `extends` decides among layers; CBK-0650 to CBK-0655. Report in `work/runs/MIS-0093/report.md`, leftovers in NB-0123. Status `review`.
