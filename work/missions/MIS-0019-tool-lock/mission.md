+++
id = "MIS-0019"
title = "The tool lock: `[[tool]]` entries of `codebase.lock`, one sha256 per platform"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0018"]
decided = ["DEC-0018", "DEC-0019", "DEC-0039"]
touches = ["crates/codebase-tools/", "crates/codebase-contract/", "crates/codebase-template/", "crates/codebase-update/", "crates/codebase/", "schema/", "tests/fixtures/contract/", "tests/fixtures/tools/", "tests/expect/tools/", "docs/tools.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase.lock` can hold the tools of a repository, as `design/05` §5 says: per tool, the exact version, the hash of the manifest used, and per platform the URL, the sha256 and how the entry was verified. The lock is read and written without losing anything it already holds, and `codebase check` can say what is wrong with its tool entries. Pure data: no download (MIS-0020).

## Why

The lock is the trust anchor (`design/05` §5, rule 2): an install verifies against it, always. It has to exist, be stable byte for byte and be checked before anything fetches.

## Constraints

- Format, in `codebase.lock` after the `[[layer]]` entries, in the order of the names: `[[tool]]` with `name`, `version`, `manifest = "sha256:<hex>"` (the SHA-256 of the manifest's bytes as read), and one table `[tool.platform.<id>]` per platform with `url`, `sha256` (64 lowercase hex digits, no prefix) and `verified`, an array of strings. A `verified` value is `tofu` or `<kind>:<detail>` where `kind` is one of `checksums`, `attestation`, `sigstore`, `minisign`, `pgp` (`design/05` §5 gives `checksums:pgp:nodejs-release-keys` as an example, so the detail may hold `:`). An empty `verified` is an error. Platforms in the order of the platform list of MIS-0018.
- `codebase-template`'s lock model (`RawLock` has `deny_unknown_fields`) gains the tools; the schema string stays `version = 1`. A lock without tools is read and written byte for byte as before: the lock of this repository and of `examples/` does not change. A lock written by this version and read by `update` (MIS-0012 to MIS-0016) keeps its tools untouched, including when the update stops on conflicts and `--continue` or `--abort` restores the lock.
- Writing is deterministic: fixed key order, LF, no timestamp, no absolute path, the same text on the three systems for the same data. Reading then writing a valid lock gives the same bytes.
- Checks, as functions over the lock and the manifests (no I/O), with codes from `CBK-0441`: a platform id that MIS-0018 does not know; a `sha256` that is not 64 lowercase hex digits; a `url` that is not `https://`; a duplicated tool name; a version that is not exact (a range, an alias such as `latest`, `lts`); an empty `verified`; a `verified` of the wrong shape. With the manifest at hand: the `manifest` hash differs from the manifest's (the manifest changed since the lock was made, `design/05` §5), a platform the manifest lists but the lock lacks when the contract's `[toolchain] platforms` names it (default: `darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-arm64-gnu`, `windows-x64`), and a locked URL that is not the one `artifact(platform, version)` gives.
- `frozen(lock, tools, platform)`: the check of `codebase install --frozen` (`design/05` §5, rule 5), a pure function: ok when every tool of the contract has an entry for `platform` with the contract's exact version; otherwise a list of what is missing, each naming the tool and the platform.
- `info` finding `CBK-04xx` from `codebase check` for every `verified = ["tofu"]` entry, and an `error` when `[policy.tools] allow_tofu = false` is set by a layer (`design/05` §5, rule 3). The contract schema has neither key yet, and the mission adds both in `crates/codebase-contract/` (`touches` was widened for it on 2026-11-26, after the first coder run stopped on this): `[policy.tools] allow_tofu` a boolean, default `true`, merged across layers with the strictest value winning (`false` beats `true`); `[toolchain] platforms` an array of platform ids of MIS-0018, validated against them, default as below; both added to the types, to their validation and layer merge, to the regenerated `schema/codebase-1.json` and to a contract test.
- The contract's `[toolchain.tools]` entries are exact versions (`design/02` §3.6): a tool of the contract with no lock entry is a `codebase check` error `CBK-04xx` saying to run `codebase tool add` (MIS-0022), and a lock entry of a tool the contract no longer lists is an error saying the same in reverse. Both only when the repository has a `[toolchain.tools]` table or a `[[tool]]` entry; a repository with neither is not checked.
- The JSON Schema `schema/codebase-lock-1.json` is created if the lock has none, and kept in step by a test. If the lock already has a schema, it is extended.
- Rust rules of `AGENTS.md`. No new dependency.

## Spikes

None.

## Out of scope

Producing entries (resolving a version, downloading, hashing real artifacts: MIS-0020 and MIS-0022). Verifying `verified` methods. Checksum files. The store. `NB-0016` (URL hygiene) belongs to MIS-0020; a lock `url` is only checked for `https://` here.

## Context

`design/05` §4, §5; `design/04` §6, §9 (the lock and its other contents); `design/02` §3.6; MIS-0018 and `docs/tools.md`; `crates/codebase-template/src/lock.rs`; notebook NB-0006, NB-0016, NB-0018; DEC-0018, DEC-0019, DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | tool entries are read and written exactly | `cargo nextest run -p codebase-template --test lock` and `-p codebase-tools --test tool_lock`: a lock with two tools on four platforms reads and writes back byte for byte (`tests/expect/tools/lock-two-tools.toml`); a lock with no tool is unchanged byte for byte (the lock of the repository root and of `examples/shop` are read and written back identical); an unknown key under `[[tool]]` or `[tool.platform.*]` is refused; every invalid shape listed under Constraints is refused with its code and the line |
| J2 | the checks and `frozen` say what is wrong | `cargo nextest run -p codebase-tools --test lock_checks`: one test per check of the Constraints, each with the exact diagnostics (code, tool, platform, line); `frozen` ok for a complete lock, and for a lock missing one platform and one tool it lists both, naming them; a lock made on macOS verifies for `linux-x64-gnu` when the platform is listed |
| J3 | `check` and `update` carry the tools | `cargo nextest run -p codebase --test check_tools --test update_tools`: `codebase check` on a fixture repository with a missing tool entry, a stale manifest hash and a TOFU entry gives the expected findings (`tests/expect/tools/check-*.txt`), `allow_tofu = false` turns the TOFU info into an error; a conflicting `update` and then `--continue`, and then `--abort`, in a repository whose lock holds tools, leaves the `[[tool]]` entries byte for byte as they were; `cargo xtask shop --check` exit 0; the full `cargo nextest run --workspace --locked`, clippy and `cargo deny check` are clean |

## Stop when

Keeping the tools through an update needs a change of the update's state schema (`codebase-update-state/1`) that breaks an existing state file: record it and ask. The lock model cannot hold the tools without a `version = 2`: record it and ask.

## Log
- 2026-11-26, orchestrator: the first coder run stopped on the Stop-when clause because `allow_tofu` and `platforms` are not in the contract schema and `crates/codebase-contract/` was not in `touches`. The contract is corrected as above (touches widened, shape of the two keys given, strictest value wins for `allow_tofu`); nothing else changed.
- 2026-11-26, coder, second run on `claude/mis-0019-tool-lock` (J1 9e8b0f0 and eeaf925 tests, e3f82b6 code; J2 8f2e819 tests, 2034a0d code; J3 ce1b0ff tests, d9ca7f9 code). `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (711 passed, 7 skipped), `cargo xtask shop --check` (exit 0) and `cargo deny check` pass on Linux. Not run: macOS and Windows. No new crate; `Cargo.lock` gains the edges `codebase-template`, `codebase-contract` and `codebase` to `codebase-tools`, and `codebase-tools` to `sha2`.
- Error codes CBK-0441 to CBK-0455, all in `crates/codebase-tools/src/diagnostic.rs`, each described once in `docs/tools.md`: 0441 tool entries unreadable, 0442 unknown platform, 0443 bad hash, 0444 URL not https, 0445 duplicated tool, 0446 version not exact, 0447 empty `verified`, 0448 `verified` of the wrong shape, 0449 manifest changed, 0450 platform missing, 0451 URL not the manifest's, 0452 trust on first use, 0453 tool of the contract not locked, 0454 entry of an unlisted tool, 0455 `--frozen`. No collision with the template (0400 to 0418, 0425, 0426), update (0419 to 0424) or tools (0427 to 0440) codes; the contract keys use the existing CBK-0108 and CBK-0109.
- Where the contract left room, the coder chose (for the owner to confirm): the lock model (`LockedTool`, `LockedPlatform`) and the reader and writer of the entries live in `codebase-tools`, which owns the format; `codebase-template` depends on it and `Lock` gains `tools`. The lock model keeps the lines it was read from (a `Line` that is always equal to another, so a lock built in code equals the same lock read), and the diagnostics of the checks point at them. The reader refuses structure (syntax, unknown or missing key, wrong type: CBK-0441, and CBK-0411 from `Lock::parse`); the values are checked by `check_lock`, so `update` carries an entry it would flag. The `[[tool]]` blocks are written after the `[[layer]]` entries and before `[files.*]`. A platform entry of the lock is matched by exact id (`linux-x64` does not stand for `linux-x64-gnu` in the lock). Manifests for `codebase check` are looked for as `tools/<name>.toml` at the root (the path of the example of `design/05` section 3), only for a plain tool name, and a tool without a file is not compared. A tool of `[toolchain.tools]` with `from`, `source` or `manager` has no lock entry. A contract tool locked at another version than the contract is CBK-0453 (the lock has it at the other version). The findings are one rule, `tool-lock`, added after the waivers: a waiver does not apply to them. `[toolchain] platforms` of two layers are joined without repeats (the default merge of arrays); an empty list and an unknown or repeated id are contract errors. `codebase lock` keeps the `[[tool]]` entries of the lock it rewrites (it still writes no `[files.*]`, as before).
- Tests fixed after their commit: `crates/codebase-tools/tests/manifest.rs` (MIS-0018's `every_invalid_fixture_has_an_expectation_and_a_table_row`) counted every `.txt` of `tests/expect/tools/` as the expectation of an invalid manifest; it now leaves out `check-*.txt`, which the mission puts there. In the tests of J3, `a_tool_installed_from_another_source_has_no_lock_entry` gained the `acme-tidy.version` file its `from` points at (rule CBK-0321 asks for it). The expected texts `check-*.txt` were added with the implementation, after reading the output, as MIS-0018 did; the tests commit asserts codes, severities, paths and lines.
- Checks run against the code before the change (ce1b0ff, tests only): `an_update_without_conflicts_keeps_the_tools` and `a_conflicting_update_and_then_continue_keep_the_tools` fail there (the tools are dropped by the update); `a_conflicting_update_and_then_abort_leave_the_lock_as_it_was` passes there, as `--abort` restores the tree from git.
- 2026-11-26, reviewer (`work/runs/MIS-0019/review.md`, light lane): valid, no blocking finding; 711 passed; writer and reader attacked from a scratch crate (write, read, write gives the same bytes), every CBK-04xx definition grepped, no collision; notebook NB-0019 and NB-0020.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option each time: the coder's interpretations stand (lock model in `codebase-tools`, exact platform ids, findings as one rule `tool-lock` that waivers do not cover, `allow_tofu` strictest wins); the data-loss risk of `codebase lock` on an unparseable lock is NB-0019, to be fixed in the next mission that touches `extends.rs`.
