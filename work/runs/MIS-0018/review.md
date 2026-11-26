# MIS-0018 review (light lane)

Reviewed commit `c167378` (branch `claude/mis-0018-tool-manifest`). Not pushed.

## Verdict: valid

No blocking finding. Every milestone line is covered by a check that can fail, and I could not make a path, URL, placeholder or SPDX rule accept what the mission forbids.

## Commands (Linux)

- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 629 run, 629 passed, 7 skipped.
- `cargo deny check`: advisories, bans, licenses, sources ok (one pre-existing unmatched ISC allowance warning).

## Milestones

| Id | Covering check |
| --- | --- |
| J1 | `tests/manifest.rs`: `valid_manifests_parse_and_reserialise_to_the_same_model` (3 valid fixtures), `each_invalid_fixture_reports_exactly_its_problems` (code, key, line per fixture), `the_rendered_diagnostics_are_the_committed_ones` (against `tests/expect/tools/*.txt`), `every_invalid_fixture_has_an_expectation_and_a_table_row` (orphans), `three-problems` reports licence, http URL and `..` together. All 16 listed cases are present as fixtures. |
| J2 | `tests/artifact.rs`: 3 manifests x 10 platform ids against `artifacts.json`; `a_platform_nobody_lists_has_no_artifact...`; `either_libc_resolves...`; `an_exact_listing_wins...`. |
| J3 | `tests/schema.rs`: committed schema equals generated, valid fixtures validate, unknown key refused, structural invalid fixtures refused; every code listed once in `docs/tools.md`. clippy and deny clean (above). |

## What I tried to break

Scratch crate outside the repository (path dependency on `codebase-tools`), about 75 inputs.

- Paths: `..` (plain, in the middle, written as `\u002e\u002e`), absolute, `C:x`, `c:/x`, backslash, `//`, trailing `/`, empty: all refused, for `bin_path` and `bins`. Windows: `a.d/acme`, `.exe`, `acme.`, `acme-{version}` all refused as extensionless.
- URLs: `http://`, `file://`, `HTTPS://`, `https:/x`, `{version}://`, bare `https://`: refused. Placeholders: `{{version}}`, `{Version}`, `{ version }`, `}{`, trailing `{`, `{libc}` on `linux-x64` and Windows, `{ext}` with `archive = "none"`: refused with CBK-0437.
- `artifact()` with versions `..`, `../x`, `1/../x`, empty, space, newline, `-1`, `a%2fb`: all CBK-0434. `1..2` accepted, harmless.
- SPDX: `GPL-3.0-only WITH ...`, `gpl-3.0-only`, `GPL-2.0+`, `MIT AND GPL-3.0-or-later`, `GPL OR AGPL`: refused. `(MIT`, `MIT OR`: syntax error. `MIT OR AGPL-3.0-only` accepted (the coder's stated, SPDX-correct choice).
- Schema vs parser: 11 manifests; wherever the parser accepts, the schema validates. The reverse is not true (see N3), which is acceptable for a schema.

## Findings

None blocking.

## Notebook candidates

- N1. `crates/codebase-tools/src/parse.rs` `path()` and `https()`: these accept a NUL or control character in a `bin_path` (`bin/x\u0000`), a newline or space in a URL (`https://a b`), an empty host (`https:///x`) and `https://@evil/x`. The mission rules (relative, no `..`, https prefix) are met, so no block, but the fetch mission (MIS-0020) should not rely on the manifest check for URL well-formedness. Suggest refusing control characters and an empty host here.
- N2. `crates/codebase-tools/src/licence.rs` `is_copyleft`: only `gpl`, `agpl`, `lgpl` followed by `-` or `+` are caught. `LGPLLR` and `LicenseRef-GPL-3.0` are accepted, and any alphanumeric token (`Foo-Bar`) is accepted: there is no check that an identifier is a real SPDX one. The owner should confirm that `Apache-2.0 OR GPL-3.0-only` being accepted matches the intent of "no GPL tool".
- N3. The schema is looser than the parser: it allows `bins = []`, `platforms = []`, duplicate platforms and a ranged `tag`, which the parser refuses (CBK-0434, CBK-0436, CBK-0440). Adding `minItems = 1` would remove two of them at no cost.
- N4. `tests/expect/tools/*.txt` were generated from the implementation (the coder says so). They are checked against the code/key/line table, so the risk is low, but wording changes need regeneration.
- N5. NB-0006 (error codes across crates, no collision check with `codebase-template` and `codebase-update`) is still open, as the coder says.
- N6. Owner decisions the coder flagged (homepage required, provenance keys only for `github-attestation`, `tag` must contain `{version}`, https-only artifact URLs) are not checked by any test of the mission's own contract: they need an owner yes before MIS-0019 builds on them.

## Process checks

- Tests before code in each of J1, J2, J3 (`8e5f510` then `cc03abc`, `59ef3f7` then `c2d7ee6`, `df4062f` then `3d0060b`).
- No assertion weakened; the one corrected expectation (`syntax-error` line, `Some(7)`) is named in the report.
- Touched files are inside `touches`, apart from `work/` (mission status, Log, report), which is the process's own. No decision edited, no `examples/` change, no secret in the diff.
- No new dependency: `Cargo.lock` gains only the new crate; `jsonschema` was already a workspace dependency.
