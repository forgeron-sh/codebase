# MIS-0054 report (coder, full lane, condensed by the orchestrator)

Branch commits (tests first except S7): `codebase-cache` crate (key schema 1, parts and digests, record as REAPI messages with prost 0.14.6, `schema/codebase-key-1.json`), `codebase explain hash <target>... [--platform] [--affected --base] [--format text|json]`, `codebase_vcs::list_files`, plan refactor exporting shared helpers, codes CBK-0600 to 0604, docs `docs/cache.md`, `cli.md`, `plan.md`, `exec.md`. `deny.toml` bans `codebase-cache` and `prost` outside their wrappers (4 lint-selftest cases).

## Checks per milestone
S7 `codebase-cache/tests/record.rs` (action digest recomputed apart by a script); J1, J2 `tests/key.rs`, `tests/parts.rs` with a 25 set golden corpus written by an independent Python encoder (`generate.py`), the Rust encoder matched on first run; J3 `crates/codebase/tests/explain_hash.rs` (37 tests: sensitivity per DEC-0060 4, insensitivity per item 5 incl. absolute path and mtime, keyless reasons, CBK-0602, no value printed, exit codes, nothing written, `--affected`); J4 `tests/expect/cache/repo-*.json` validated against the schema; J5 unit test `cache/key_vs_affected.rs` over 2000 generated repositories, both directions, fails under three injected faults; J6 docs, timing (release, warm): 10000 input files 0.11 s, this repository 0.07 s.

## Deviations
`env_files` keep application order; codes CBK-0603 and CBK-0604 added; a selected directory is CBK-0601; J5 lives as a unit test of the binary (the gathering lives in the binary, `codebase-cache` must not depend on the plan crate); JSON leaves out machine dependent allowlist names; tracked-but-missing files and submodules skipped; a link is keyed by its target, one leaving the repository makes the task keyless; `GOTOOLCHAIN` covered by the toolchain; `CODEBASE_MATRIX_PROJECT` not hashed; S7 code written with its tests; `plan::build_with_workspace` added; `exec::fail` became `pub(crate)`.

## Tests changed after their commit
`explain_hash.rs`: four wrong expectations fixed, the `CODEBASE_MATRIX_PROJECT` assertion removed, an unused helper removed, a `CODEBASE_BLESS` switch added.

## Gate (Linux)
fmt, clippy, deny, lint-selftest, shop --check, codebase check green; nextest 1703 passed, 1 failed (a ci.yml test, only because the coder's base still had the experiment commit; fixed by the merge). gitleaks and dependency-cruiser not run here.

## Not checked (macOS and Windows only)
Byte equality of `tests/expect/cache/repo-*.json` across systems (J4 main claim), exec bit from the index mode on Windows, Windows symlinks (index mode 120000), tool identity test (Linux only). macos-15 and windows-2025 entries left commented.
