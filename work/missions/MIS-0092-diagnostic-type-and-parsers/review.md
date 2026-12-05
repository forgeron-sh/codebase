# MIS-0092 review (reviewer)

## Verdict: valid

No blocking finding. Reviewed at head 64efb5c.

## CI cited

`ci` run 47545801516 on sha 64efb5c3b265ae3fd236f830dba2d99141bccff6: run `completed` / `success`; Linux job `check (ubuntu-24.04)` success (nextest ran 2210 tests, workspace-wide, including the crate's four test files). The `cargo deny` job is not part of the `ci` run (the coder says the first real run is `nightly.yml`), so D4's `cargo deny check` stays unproven until then (see finding 2).

## New tests run by name

`cargo test -p codebase-diagnostic --test diagnostic` 12 passed; `--test schema` 3 passed; `--test parsers_text` 24 passed; `--test parsers_structured` 17 passed.

## Milestones

| Line | Covering check | Verdict |
| --- | --- | --- |
| D1 | `tests/diagnostic.rs` (round trip, unknown field, range rules, `to_finding` per field), `tests/schema.rs` (committed schema equals generated one, closed, accepts goldens) | true |
| D2 | `tests/parsers_text.rs`: goldens of rustfmt, oxlint, biome, eslint; malformed JSON with line/col; unmatched lines counted; UTF-16 column converted, mid-character refused | true |
| D3 | `tests/parsers_structured.rs`: SARIF of `codebase check` and of oxlint, clippy JSON with `MachineApplicable` edits and none for `Unspecified`/`MaybeIncorrect` | true |
| D4 | docs/diagnostics.md, design/11 present; clippy clean per CI; `codebase check --strict` run by the coder; `cargo deny check` not run by anyone yet | true except deny: pending nightly |

The coder's reported behaviours do not make a milestone line false. Pathless SARIF results being an error is stated in the parser doc and a test (`a_result_with_no_file_is_an_error_naming_it`); the mission's SARIF line only asks to read the repository's own check report, and the committed capture is read. json-path giving no edits: D2 asks for expected diagnostics of oxlint/biome/eslint, not edits; the contract text for json-path has no edits. Columns converted only with a `LineSource`: D2 asks "a UTF-16 column is converted", tested with a source. All three are notebook candidates (N1 to N3 of NB-0123 already; N1 is the one to settle before MIS-0098).

## Checks on the process

- Tests before code: each milestone has a `test(...)` commit before its `feat(...)` commit. Tests fixed after commit are named in the report (3 items), plausible, none weakens an assertion.
- Fixtures: names carry the tool and version (rustfmt 1.8.0, clippy 0.1.93, oxlint 1.96.0, biome 2.6.10, eslint 10.16.0); contents are the genuine formats (oxlint `diagnostics[].labels[].span`, real rustfmt `Diff in src/fmt.rs:1:` hunks, clippy rendered output); edits after capture are listed in `fixtures/README.md` and are only paths and a timestamp. Goldens are separate JSON files, said to be derived by an independent script and read by hand; I found none that looks produced by the parser (the oxlint SARIF and JSON goldens agree on content, 1-based, exclusive ends).
- deny.toml and codebase.toml: the `wrappers` additions for `codebase-contract` and `codebase-model` are the right and minimal ones, since the new crate is their only new dependant; the `pure-core` `deny.to` gains `cargo:codebase-diagnostic`. `jsonschema` dev-dependency is already used by `codebase-tools`; no new third-party crate in Cargo.lock beyond the workspace member.
- Contracts: the mission file changes only its `status` and Log; no decision edited. No secret seen.

## What I tried to break

Scratch program in /tmp/scratch92 (outside the repo), calling every parser:
- 200000-deep JSON into sarif, cargo and json-path: clean `ParseError` (serde recursion limit), no stack overflow.
- Invalid UTF-8 into sarif, cargo, diff, regex: error at offset/line, no panic.
- Regex options `(?:a{1000}){1000}`, `\p{L}{100000}`, `(x?){5000}{1000}`: compile-size error as a `ParseError`; `(a*)*b` on a 5 MB line: 9 ms (linear engine).
- Huge/odd numbers (line `99999999999999999999`, `4294967296`, `1e999`, `1.5e300`, `-3`, line 0): errors or unmatched, never wraps; column `4294967295` accepted unconverted.
- Hostile paths (`../../etc/passwd`, `/etc/passwd`, `file:///../../etc/passwd`, `a%00b`) in regex, diff, sarif and cargo: all rejected with the path named.
- Diff hunk counts `-1,99999999999` and an overflowing start: clean error, no allocation.
- Columns on `a😀b`: UTF-16 cols 1,2,4,5 map to 1,2,3,4, cols 3, 6, 7 refused; UTF-8 byte cols 5 refused, 6 maps to 3. Correct.
Nothing broke.

## Findings

1. Not blocking, process: `tests/fixtures/diagnostic-rust/` sits at the repository root, outside the `touches` list (`tests/` is not listed), although the mission text says the small crate is written "under `tests/fixtures/`". The text is ambiguous; the owner should accept or amend `touches`.
2. Not blocking, pending: `cargo deny check` has not run on this change (not installed for the coder, not in `ci`). The edits look right by reading, but the nightly run is the proof; do not read D4 as fully verified until then.

## Notebook candidates

- NB-0123 N1: pathless SARIF results (`codebase check --format sarif` writes them for repository-level findings) make the crate unable to read back its own tool's report; choose between optional `path` and skip-and-count before MIS-0098.
- json-path has an unlisted `^` operator (parent element) and rejects a leading `$.`; worth stating in docs/diagnostics.md that `$` is not accepted if it is not already.
- The CI `ci` run does not run `cargo deny`; consider running it on PRs that touch `deny.toml`.
