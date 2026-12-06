# MIS-0018 report (tool manifest)

Written by the orchestrator from the coder's final message: the coder's session could not create this file. Nothing below was re-verified by the orchestrator.

Status: mission set to `review`, branch `claude/mis-0018-tool-manifest` (base 8eb1070). No pull request, nothing merged.

## Commits

J1 tests `8e5f510`, J1 code `cc03abc`, J2 tests `59ef3f7`, J2 code `c2d7ee6`, J3 tests `df4062f`, J3 code `3d0060b`, status and Log `7c6998b`.

## Results reported (Linux)

- `cargo fmt --all --check` clean; clippy clean; `cargo nextest run --workspace --locked`: 629 passed, 7 skipped (20 in `codebase-tools`); `cargo deny check` ok (one pre-existing ISC allowance warning).
- No new dependency (`jsonschema` as a dev-dependency only). Not run: macOS, Windows.

## What was built

New pure crate `crates/codebase-tools`: `parse(path, text)` returns a typed `Manifest` or every problem found (code, what, why, fix, manifest path, key path, line when known); `Manifest::artifact(platform, version)` gives URL, archive kind and `bin_path`, or none for the platform; `json_schema()` committed as `schema/codebase-tool-manifest-1.json`; `docs/tools.md`; fixtures `acme-*` (3 valid, 16 invalid) and `tests/expect/tools/`. Codes `CBK-0427` to `CBK-0440` (licence, not https, TOML syntax, unknown key, missing key, wrong type, schema, value, unknown platform, duplicate platform, placeholder, unsafe path, Windows extension, ranged tag), all in `crates/codebase-tools/src/diagnostic.rs`.

## Milestones to checks

J1: `tests/manifest.rs` (round trip, each invalid fixture's code/key/line, rendered text, orphan check, licence and path rules). J2: `tests/artifact.rs` (3 manifests x 10 platform ids against `artifacts.json`, no artifact, either libc, exact listing wins, models built in code). J3: `tests/schema.rs` (committed schema equals generated, valid fixtures validate, unknown key refused) and every code listed once in `docs/tools.md`.

## Tests fixed after their commit

`syntax-error` expected `line = None`, corrected to `Some(7)`; the `tests/expect/tools/*.txt` files were generated from the implementation and read, not written first (the oracle written first is the code/key/line table and `artifacts.json`); one clippy `collapsible_if`. No assertion weakened.

## Where the contract left room (owner to confirm)

`homepage` required, non-empty; `provenance` keys only for `github-attestation` (`repo`, optional `signer_workflow`), the other three kinds accept `kind` alone; "ranged version" read as a `tag` with `^ ~ * < > = | ,` or whitespace (`CBK-0440`), and a `tag` must contain `{version}`; artifact URLs https only; `{ext}` is the archive extension and an error with `archive = "none"`; `bin_path` takes the same placeholders as `url`; `[verify]` URLs allow `{version}` only; lookup: exact platform, then `-gnu`, then `-musl` for `linux-x64`/`linux-arm64`, and "either libc" listing as fallback; SPDX `A OR B` needs one acceptable side, `A AND B` all, any `gpl-`, `agpl-`, `lgpl-` refused; `name` a plain folder name; `artifact()` returns `Box<Diagnostic>`.

## Left over

The pull request, the review, the flow-log row, macOS and Windows in CI. NB-0006 (error codes across crates) is not addressed: nothing checks collisions with the codes of `codebase-template` and `codebase-update`.
