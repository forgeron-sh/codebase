# MIS-0092 report (coder)

## What I built

A new pure crate, `codebase-diagnostic` (depends on `codebase-contract`, `codebase-model`, `regex`, `schemars`, `serde`, `serde_json`; `jsonschema` as a dev-dependency for the schema test; no new third-party crate). It holds:

- `Diagnostic` of `codebase-diagnostic/1` with the fields of the contract, `Range` (1-based, scalar-value columns, exclusive end), `Edit`, `validate` (ranges, also of the edits; relative `/` paths; a non-empty rule), `from_json`, `stamp` (the caller sets capability, engine and version; parsers leave them empty), `to_finding` and the committed schema `schema/codebase-diagnostic-1.json` with its generator example.
- Five parsers: `sarif`, `cargo_json`, `regex_lines`, `json_path` and `unified_diff`, each `parse(input, &Options)`. Errors are a `ParseError` with a `Position` (byte offset, line, line and column, item path such as `runs[0].results[3]`, or the options). Columns in UTF-16 or bytes are converted when the caller gives a `LineSource` (`parse_with_lines`, `parse_counted`).
- `docs/diagnostics.md`, the crate line and dependency line in `design/11`, a sentence in `design/19` section 6, `deny.toml` wrappers and the `pure-core` rule of `codebase.toml` extended with the new crate.

Fixtures were all captured by running the real tools (none by hand): rustfmt 1.8.0 `--check` and clippy 0.1.93 (toolchain 1.93.0) on the small crate `tests/fixtures/diagnostic-rust`; oxlint 1.96.0 (`--format json` and `--format sarif`), Biome 2.6.10 (`--reporter=json`) and ESLint 10.16.0 (`-f json`) through `npx` with exact versions, on a two-file sample; the SARIF of this repository's `codebase check --format sarif`. Edits made after capture (absolute paths, oxlint's `start_time`, rustfmt's `src/../src` path) are listed in `crates/codebase-diagnostic/tests/fixtures/README.md`. The goldens were derived by a script written independently of the parsers and read by hand. The only hand-written inputs are the small inline SARIF and rustc documents in `parsers_structured.rs`, needed for fixes, levels and URIs that the captures do not contain.

## Milestones and checks

| Line | Check | Result |
| --- | --- | --- |
| D1 type, JSON, schema | `cargo test -p codebase-diagnostic --test diagnostic` (round trip, unknown field refused, range rules, paths, `to_finding` field by field, no offset in the schema) and `--test schema` (committed schema equals the generated one, closed, accepts every golden, refuses an unknown key) | 12 and 3 tests pass |
| D2 regex, json-path, diff | `--test parsers_text`: goldens of rustfmt `--check`, oxlint, biome, eslint; malformed JSON with line and column; missing field named; unmatched lines counted; UTF-16 and UTF-8 column converted, mid-character column refused | 24 tests pass |
| D3 SARIF, cargo JSON | `--test parsers_structured`: goldens of the SARIF of oxlint and of `codebase check`, clippy JSON with the `MachineApplicable` edits and none for `Unspecified` or `MaybeIncorrect`; levels, fixes, URIs, `columnKind`, errors with position | 17 tests pass |
| D4 docs and graph | `docs/diagnostics.md`, `design/11`; `cargo clippy -p codebase-diagnostic --all-targets --locked -- -D warnings` clean; `codebase check --strict` exits 0 on this repository (one info, the delegate rule note that was there before); `cargo deny check` not run: not installed here | partly run |

At the end: `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean (see the final lines of the session); no workspace tests were run.

## Tests fixed after their commit

- `diagnostic.rs`, `no_field_of_the_schema_is_a_byte_offset`: it searched the whole schema text for "byte", which the field descriptions contain ("never bytes"). It now checks the names of the properties. Fixed in the D1 code commit.
- `parsers_text.rs`, the `GIT_DIFF` constant: the second hunk header said `-10,5 +10,6` for a hunk of 4 old and 5 new lines. Corrected to `-10,4 +10,5` (and the detail assertion) in the D2 code commit.
- In the D3 code commit, clippy-only edits to the tests (`expect_err` for `err().expect`, no wildcard arm); no assertion changed.

## Decisions where the mission left room

- `Diagnostic.detail` and `edits` are optional (the contract's list did not mark `detail`); `edits` is omitted when empty.
- A diagnostic needs a path: a SARIF result with no file is an error (the parser cannot produce a `Diagnostic` for it); a result with a file and no region is at 1:1. See NB-0123 N1.
- Range ends are exclusive, as in SARIF, rustc (`column_end`) and Biome.
- `to_finding` puts the engine, the engine's rule, the normalised rule, the range end, the number of edits and the engine's detail in the finding's `detail`; the default fix is "Fix it as the `<engine>` rule `<rule>` says; see the detail."
- Column conversion is opt-in through a `LineSource` the caller supplies, because the crate reads no file; without it columns are kept as given.
- json-path: `^` (parent element) was added so that ESLint's `[*].messages[*]` can reach `filePath`; without it the declarative form cannot read ESLint. No filters, no indexes. It gives no edits (offsets, not lines).
- cargo JSON: `fix_text` is the first `help` child; the clippy documentation link goes to `docs`; messages without a span are skipped.
- The unified diff parser reads both `diff -u`/`git diff` and rustfmt's `Diff in <path>:<line>:` form (and the older `at line`).

## What I could not do

- `cargo deny check`, `cargo nextest` and the CI workflows are not available here; `cargo test -p codebase-diagnostic` replaced nextest. `deny.toml` was edited by reasoning (the two `wrappers` lists), the first real run is `nightly.yml`.
- I did not open the pull request or push: the orchestrator does.
- The mission's check D2 says rustfmt `--check` output of toolchain 1.93.0: it is the output of `rustfmt 1.8.0` on the 1.93.0 toolchain; the file name carries `1.8.0`.

Leftovers are in `work/notebook/NB-0123-mis-0092-leftovers.md`.
