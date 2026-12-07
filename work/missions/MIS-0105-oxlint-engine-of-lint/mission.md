+++
id = "MIS-0105"
title = "oxlint runs as the engine of `lint` for TypeScript, and the ts kinds require `format` and `lint`"
status = "running"
delivery = "DLV-0015"
decided = ["DEC-0071", "DEC-0072", "DEC-0073", "DEC-0018", "DEC-0019", "DEC-0092"]
closes = []
context = ["design/19-capabilities-and-engines.md", "docs/capabilities.md", "docs/diagnostics.md", "docs/tools.md", "registry/tools/README.md", "crates/codebase-diagnostic/tests/fixtures/oxlint/", "work/missions/MIS-0101-typescript-format-engines/mission.md", "work/missions/MIS-0101-typescript-format-engines/report.md", "work/missions/MIS-0103-clippy-engine-of-lint/report.md"]
touches = ["registry/tools/", "crates/codebase/tests/registry.rs", "crates/codebase/tests/engine_oxlint.rs", "layers/ts/", "examples/shop/", "docs/capabilities.md", "docs/tools.md", ".github/workflows/tools-real.yml", "work/missions/MIS-0105-oxlint-engine-of-lint/"]
mode = "afk"
review = []
depends_on = ["MIS-0101"]
budget = 150
+++

## Why

DLV-0015's exit criterion 3 says that TypeScript runs on oxlint, oxfmt and vitest. MIS-0101 brought oxfmt. This mission brings oxlint, the `lint` engine chosen by design/19 §12.1, and makes the ts kinds require `format` and `lint` now that both have an engine.

## Goal

1. `registry/tools/oxlint.toml` is written from the vendor's primary sources, never from memory (DEC-0018, DEC-0019), with its section in `registry/tools/README.md` and its row in `crates/codebase/tests/registry.rs`.
2. `layers/ts/engines/oxlint.toml` provides `lint`. It has:
   - a `[lint.check]` table whose output is read by an existing parser, checked against the real output already captured in `crates/codebase-diagnostic/tests/fixtures/oxlint/`;
   - the project's sources as inputs;
   - a certified range at the pinned version.
3. The `ts` layer sets oxlint as the engine of `lint`. Its `package` and `app` kinds require `format` and `lint`. It writes its entry under `## Unreleased` in its CHANGELOG and leaves `version` alone (DEC-0092).
4. On a fixture TypeScript project with one lint defect, `codebase run lint` exits 1 and prints one diagnostic with path, line and the oxlint rule. On a clean project it exits 0.

## Out of scope

- Mapping oxlint rules to a shared vocabulary (`eslint:`, DLV-0020).
- A renderer for the `lint` settings: oxlint runs with its defaults, and `native` passes through what MIS-0100 allows.
- Type-aware linting.
- vitest and `test` (MIS-0104).
- `fix` mode (MIS-0102).

## Acceptance

- [ ] `cargo nextest run -p codebase --test registry` passes with the oxlint manifest checked against its hand-written table.
- [ ] `cargo nextest run -p codebase --test engine_oxlint` passes:
  - parsing the captured fixture gives its golden;
  - on the defect fixture, the run reports the diagnostic;
  - a clean fixture exits 0;
  - a second run with the cache is a hit with the same diagnostics.
- [ ] A real-tool test is added to the network tests that `.github/workflows/tools-real.yml` runs. It is run once locally where the network allows, and the report says whether it ran.
- [ ] `cargo xtask shop` regenerates `examples/shop/`, which stays strict-clean now that its TypeScript projects require `format` and `lint`. `codebase check --strict` exits 0 on this repository.
- [ ] `docs/capabilities.md` and `docs/tools.md` say what changed. `cargo test --workspace` and `python3 .nanofactory/check.py` pass.

## Stop when

Done: the acceptance holds, the report has its front matter, and the status is `done`.

Stop early when:
- **oxlint cannot be installed and verified with today's manifest format.** Set `human`, and say in the report what the format lacks.
- **`examples/shop` cannot stay strict-clean with the requirement.** Set `problem` and record why.
- **the budget is spent.** Set `problem`.
