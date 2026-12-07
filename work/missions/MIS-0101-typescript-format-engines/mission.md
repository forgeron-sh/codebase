+++
id = "MIS-0101"
title = "TypeScript has two engines of `format`, oxfmt and a second one, rendered from the same settings, and switching between them changes one line of the contract"
status = "running"
delivery = "DLV-0015"
decided = ["DEC-0071", "DEC-0072", "DEC-0073", "DEC-0018", "DEC-0019", "DEC-0085", "DEC-0092"]
closes = []
context = ["design/19-capabilities-and-engines.md", "docs/capabilities.md", "docs/diagnostics.md", "docs/tools.md", "registry/tools/README.md", "registry/tools/node.toml", "work/missions/MIS-0100-engine-config-rendered/mission.md", "work/missions/MIS-0100-engine-config-rendered/report.md", "layers/rust/engines/rustfmt.toml", "layers/ts/layer.toml"]
touches = ["registry/tools/", "crates/codebase/tests/registry.rs", "crates/codebase/tests/engine_ts_format.rs", "crates/codebase/src/", "crates/codebase-diagnostic/", "layers/ts/", "examples/shop/", "docs/capabilities.md", "docs/diagnostics.md", "docs/tools.md", ".github/workflows/tools-real.yml", "work/missions/MIS-0101-typescript-format-engines/"]
mode = "afk"
review = ["contract"]
depends_on = ["MIS-0100"]
budget = 240
+++

## Why

DLV-0015's exit criterion 3 asks that two engines of one capability (`format`: oxfmt and one other) give the same diagnostic fields for the same defects in a fixture, and that switching from one to the other changes one line of the contract. design/19 §12.4 chose oxfmt as the first TypeScript formatter, with Prettier as the second engine that proves the swap. Its oxfmt is below 1.0, so the certified range must be tight.

## Goal

1. **Tool manifests.** `registry/tools/` holds a manifest for oxfmt and one for the second engine. Each is written from the vendor's primary sources, never from memory (DEC-0018, DEC-0019), with its section in `registry/tools/README.md` and its row in `crates/codebase/tests/registry.rs`.
   - The second engine is **Prettier** if today's manifest format (`docs/tools.md`) can install and verify it.
   - Otherwise it is **Biome**, a native binary, and the report says why Prettier could not be described.
   - If neither fits without a new mechanism of the manifest format, stop with `human` (see "Stop when").
2. **Engines.** `layers/ts/engines/oxfmt.toml` and the second engine's file provide `format`, each with:
   - a `[format.check]` table that writes nothing;
   - a parser that gives one diagnostic per unformatted file (path, the engine named in the detail);
   - a certified range at the pinned version;
   - a renderer (MIS-0100's mechanism) for the format settings of DEC-0085 §1: `line_width`, `indent`, `quotes`, `line_endings`.

   The `ts` layer sets oxfmt as the engine of `format`, with its entry under `## Unreleased` in its CHANGELOG and no change of `version` (DEC-0092).
3. **Swap.** On a fixture TypeScript project with two defects and `settings = { line_width = 80, quotes = "double" }`:
   - both engines report the same paths and the same severity;
   - changing `engine = "oxfmt"` to the second engine's name changes nothing else of the contract;
   - both renderers produce configs that apply the same settings.

## Out of scope

- oxlint, vitest and `test` (a later mission).
- `fix` mode, `codebase fix` and `engine switch` (MIS-0102).
- Rule maps and `duty switch` (DLV-0020).
- Making the `ts` kinds require `format`: `examples/shop` must stay strict-clean, and the requirement comes with the lint and test engines.
- The rust layer, `codebase.toml` and `codebase.lock` of this repository: MIS-0103 runs in parallel and edits them.
- Renaming capability and engine (DLV-0018).

## Acceptance

- [ ] `cargo nextest run -p codebase --test registry` passes with the two new manifests checked against their hand-written tables.
- [ ] `cargo nextest run -p codebase --test engine_ts_format` passes:
  - parsing captured real outputs of both tools (fixtures committed under `crates/codebase-diagnostic/tests/fixtures/`) gives the expected diagnostics;
  - the rendered configs of both engines are checked against goldens for the same settings;
  - a setting a renderer cannot translate is CBK-0666, as MIS-0100 defines it;
  - the swap fixture gives equal `path` and `severity` sets for both engines;
  - the two contracts differ by one line.
- [ ] Real-tool tests (install from the real downloads, run on the fixture) are added to the network tests that `.github/workflows/tools-real.yml` runs, as for node and bun. They are run once locally where the network allows, and the report says whether they ran.
- [ ] `cargo xtask shop` leaves `examples/` committed, and `codebase check --strict` exits 0 on this repository.
- [ ] `docs/capabilities.md`, `docs/diagnostics.md` (if a parser changed) and `docs/tools.md` say what changed.
- [ ] `cargo test --workspace` and `python3 .nanofactory/check.py` pass.

## Riskiest invariant

The same settings give the same formatting decisions in both engines' rendered configs (width, indent, quotes, line endings), so a swap changes no setting silently.

## Stop when

Done: the acceptance holds, the report has its front matter, and the status is `review`.

Stop early when:
- **neither Prettier nor Biome can be installed and verified with today's manifest format.** Set `human`, and say in the report what the format lacks.
- **a setting has no equivalent in one engine.** Record it as a ticket in triage and leave it out of the swap fixture. This is not a stop.
- **the budget is spent.** Set `problem`.
