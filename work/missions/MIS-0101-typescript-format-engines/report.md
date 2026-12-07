+++
mission = "MIS-0101"
date = "2026-12-07"
minutes = 45
budget = 240
budget_exceeded = false
review = ["contract"]
verdict = "pending"
blocking = 0
cause = "none"
verified = [
  "cargo nextest run --workspace: 2561 tests, 2558 passed on the first run; the 3 failures are 2 tests of layers_rules (fixed, see deviations) and run_checks_github an_interrupt_during_the_posting_stops_it (flaky: 3 passes and 2 failures over five runs, in code this mission does not touch)",
  "cargo nextest run -p codebase --test layers_rules --test engine_ts_format --test run_checks_github after the fix: 33 of 34 pass, the one failure being the interrupt test",
  "registry (manifests against their hand-written tables) and engine_ts_format: parsing of captured real outputs of both tools, goldens of both rendered configs, CBK-0666, equal path and severity sets on the swap fixture, contracts that differ by one line",
  "cargo test --workspace --doc: all ok",
  "cargo clippy --workspace --all-targets -- -D warnings; cargo fmt --check",
  "cargo xtask shop: only examples/shop/codebase.lock changed (the tree hash of the ts layer), committed",
  "codebase check --strict exits 0 (20 rules, 0 errors, 0 warnings)",
  "python3 .nanofactory/check.py",
  "oxfmt 0.82.0 and Prettier 3.10.2 from the real Linux x64 archives, through the loopback server of the tests",
]
not_verified = [
  "oxfmt_real and prettier_real with CODEBASE_NETWORK_TESTS=1: stopped at the first download (NB-0050), run by CI job oxfmt-prettier of tools-real.yml",
  "macOS, musl and arm64 archives of oxfmt: described by the manifest, never executed",
  "Windows: the command of both engines runs through sh",
  "the interrupt test on origin/main (not compared)",
]
deviations = [
  "second engine is Prettier 3.10.2: today's manifest format can install and verify it (with node), so Biome was not needed",
  "files outside touches: crates/codebase-contract/ (renderers: JSON syntax, UntranslatableValue), crates/codebase-diagnostic/src (regex adapter: `line` optional, defaults to 1) and its tests/fixtures, tests/fixtures/ts-format, tests/golden/ts-format, tests/expect/registry, crates/codebase/tests/ (oxfmt_real.rs, prettier_real.rs, support/), registry/tools/README.md, work/tickets/triage/",
  "test changed after its commit: crates/codebase-diagnostic/tests/parsers_text.rs, the first pattern of the list of refused patterns, the one without a `line` group, was removed because `line` is now optional",
  "test changed after its commit: clippy fixes in engine_ts_format.rs and support/ts_format.rs",
  "the format-engine fragment moved from layers/ts/rules/format-engine/rule.toml to rules/versions-exact/rule.toml: a layer merges only rule.toml of its rules, and layers_rules and `codebase rules test` require pass and fail fixtures with a finding, which a fragment does not have (ticket in triage)",
  "layers/ts: entry under ## Unreleased of its CHANGELOG, version unchanged (DEC-0092)",
  "real downloads could not run locally: the proxy of the session re-signs TLS and Codebase trusts the built-in Web PKI roots only (NB-0050); the real archives were served from a loopback server instead",
  "oxfmt and Prettier install trust on first use: no checksum is published that a manifest could pin",
  "the report was written by heredoc and the mission folder pushed with the same commit",
]
tickets_created = [
  "work/tickets/triage/MIS-0101-oxfmt-prettier-leftovers.md",
  "work/tickets/triage/MIS-0101-ts-layer-fragment-needs-a-rule.md",
]
+++

## Summary

The `ts` layer has two engines of `format`, oxfmt (0.82.0) and Prettier (3.10.2), each with a manifest in `registry/tools/`, a `[format.check]` table that writes nothing, a parser with one diagnostic per unformatted file, a certified range at the pinned version and a renderer of the four settings of DEC-0085 section 1 (`line_width`, `indent`, `quotes`, `line_endings`), both into JSON (`oxfmtrc.json`, `prettierrc.json`). The layer sets oxfmt; a repository switches with `engine = "prettier"` in its own `[capabilities.format]`, one line, provided `[toolchain.tools]` holds Prettier and `node`.

The renderers of `codebase-contract` now write JSON as well as TOML, and a value a renderer cannot translate is CBK-0666 (`UntranslatableValue`). The regex adapter of `codebase-diagnostic` accepts a pattern without a `line` group (the line is then 1), because both tools print file paths only.

## Acceptance

| Check | Result | How it was checked |
| --- | --- | --- |
| registry | pass | the two new manifests against their hand-written tables |
| engine_ts_format | pass | captured outputs, goldens, CBK-0666, swap fixture, one-line difference |
| real-tool tests | added, not run locally | `oxfmt_real`, `prettier_real` and the job `oxfmt-prettier`; local run stopped at NB-0050; the loopback run on the real Linux x64 archives passed |
| shop and strict | pass | `cargo xtask shop` (lock only), `codebase check --strict` exits 0 |
| docs | pass | capabilities, diagnostics, tools, registry README |
| workspace and method check | pass except one flaky test | see `verified` |

## Notes

For the reviewer (`contract`):
- The riskiest invariant is the equality of the two rendered configs for the same settings: the goldens are `tests/golden/ts-format/oxfmtrc.json` and `prettierrc.json`, and `engine_ts_format.rs` compares them setting by setting.
- A setting with no equivalent in one engine would be a ticket; none was found among the four.
- The interrupt test of `run_checks_github` is flaky and unrelated (ticket MIS-0101-oxfmt-prettier-leftovers).
