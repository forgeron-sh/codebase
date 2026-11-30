# MIS-0029 review (reviewer, light lane)

Branch `claude/mis-0029-node-manifest` at 62d68fd (PR #51), reviewed 2026-11-30.

## Verdict: valid

No blocking finding. Every milestone line has a check that was seen to pass, and the J2 check was seen to fail on the code before. Both attacked invariants held. The Windows `--strict` change (515b986) narrows the test, but it is justified and documented (below). The owner should still acknowledge it, because it goes beyond the letter of N5.

## Command results

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1098 run, 1098 passed, 9 skipped (cargo-deny was installed, so the `xtask::j2` deny tests ran and passed) |
| `cargo nextest run -p codebase --test registry --test tool_cli --locked` | 22 run, 22 passed |
| `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real --locked` | 1 run, 1 passed (36.4 s, Linux x64, real nodejs.org) |
| J2 test at 2df8e10 (before 44322ee), in a scratch clone | fails: `left: 0` (exit 0, lock written), as the report says |
| CI `ci` at 62d68fd | success on Linux, macOS and Windows |
| CI `tools-real` at 62d68fd (jobs 141982828303, 141982828822, 141982829035) | `node_real` PASS on Linux (17.3 s), Windows (15.8 s) and macOS (15.2 s) |
| CI `tools-real` at 4d05f7d (job 141975092853, Windows) | failed on `exec --strict node`, with "Assertion failed: ncrypto::CSPRNG(nullptr, 0)" in the log, as the report says |

`cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` were not run separately: the `ci` workflow at 62d68fd covers them and is green.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | `crates/codebase/tests/registry.rs`. `every_manifest_of_the_registry_parses`; `node_gives_the_hand_written_url_archive_and_bin_path_of_each_platform` compares URL, archive and `bin_path` against `tests/expect/registry/node-24.22.3.txt` for all 8 concrete platforms, with `linux-arm64-musl` as `none`; it also requires that the manifest lists exactly the table's platforms and has no archive other than tar.gz or zip. `the_checksum_file_of_24_22_3_has_one_line_per_artifact_with_the_table_digest` checks the fixture. `the_reader_of_codebase_fetch_finds_the_table_digest_of_each_platform` runs the real reader. `node_lists_its_versions_from_index_json_and_verifies_with_shasums256` checks the source, `path`, checksums and that there is no provenance. `a_v_prefixed_version_is_refused...` | yes |
| J2 | `tool_cli::an_artifact_setup_cannot_extract_is_refused_with_both_files_unchanged`. It checks exit 1, the exact stderr (`tests/expect/toolcli/add-unextractable.txt`, CBK-0490 for each platform, with the fix), that the contract is unchanged byte for byte, that there is no lock, and that the server got 0 requests. It fails before the fix (seen above). There is one list of extractable kinds: `codebase_fetch::EXTRACTABLE`, read by both `extract` and `tool_add::unextractable` | yes |
| J3 | `crates/codebase/tests/node_real.rs` and `.github/workflows/tools-real.yml`. The test is green locally on Linux and in CI on all three systems. The triggers are the N5 paths plus the test and the workflow; there is no schedule. Windows `--strict` is narrowed, see below | yes, with the narrowing below |

## What I tried to break

All the work was done in temporary directories under the session scratchpad, outside the repository. The only paths used were those directories.

**1. `tool add` never writes when any platform's artifact cannot be extracted.** I used a Python loopback server through `CODEBASE_TEST_LOOPBACK` and the debug binary of 62d68fd. Every scenario ran on a fresh git repository and a fresh `CODEBASE_HOME`, and I compared both files byte for byte before and after.

- Mixed manifest (tar.gz for linux-x64-gnu, tar.xz for darwin-arm64, zip for windows-x64), three platforms in the contract: exit 1, one CBK-0490 for darwin-arm64, files unchanged, 0 requests.
- The same manifest against an existing lock and a pinned contract, once at a new version (1.3.0) and once at the version already locked (1.2.0): exit 1, both files unchanged byte for byte, 0 requests. The refusal comes before the "already pinned and locked" shortcut.
- All tar.xz, contract `linux-x64-gnu`, `linux-x64-musl`, `linux-x64` (either libc) and `darwin-x64`, with the artifact listed under the either-libc id: four CBK-0490 errors, one for each platform, nothing written, 0 requests.
- `acme@latest` with `--github-api https://ghe.acme.example/api/v3`, and again with `CODEBASE_GITHUB_API`: exactly one API request, then exit 1, nothing written, no download.
- gnu tar.gz with musl tar.xz: a contract with `linux-x64-musl` is refused. A contract with only `linux-x64` is locked from the gnu tar.gz, which is consistent with `Manifest::artifact` (gnu is looked up first), and the check uses the same lookup as the locking.
- tar.xz only on a platform outside the contract: locked for the others, exit 0. This is correct.

None of these broke the invariant.

**2. The manifest matches nodejs.org.** I fetched `index.json`, `SHASUMS256.txt` of v24.22.3 and of v26.13.1, and all 14 tar.gz and zip archives of both versions into a temporary directory. Each archive's SHA-256 matched its line (14 of 14 OK). I listed every archive and then deleted it. Results:

- the fixture `tests/fixtures/registry/node-v24.22.3-SHASUMS256.txt` is byte-identical to the live file;
- the 7 digests and URLs of the expected table match the live file;
- there is no `linux-arm64-musl` file in either release;
- each archive has exactly one top folder named after the archive;
- on Unix, `bin/node` is a regular file, and `bin/npm` and `bin/npx` are links to `../lib/node_modules/npm/bin/*-cli.js`;
- on Windows, `node.exe`, `npm.cmd` and `npx.cmd` sit at the top of the folder;
- v24.22.3 ships `corepack` and v26.13.1 does not;
- in `index.json`, the first entry is `v27.0.0-alpha.0.2.0`, the newest LTS is v26.13.1 "Lithium" (2026-11-10), and npm for v24.22.3 is 11.19.1.

All of this matches `node.toml`, the table and `registry/tools/README.md`.

## The Windows `--strict` change (515b986)

This is a narrowing, not a silent weakening:

- the store-path check still runs on every system, without `--strict`, where before it ran only with `--strict`;
- on Windows the test asserts the failure as it is (non-zero exit, and `CSPRNG` on stderr), so the test will fail when `--strict` starts working, which forces the full check to be restored;
- the change is named in the report, in NB-0045 and in `registry/tools/README.md`, and the CI log confirms the abort.

What Windows loses is proof that `exec --strict -- node` works. That is a real product defect (NB-0033: the allowlist has no `SystemRoot`), not a test defect. N5 forbids changing `exec` in this mission and allows a Windows-only reduction recorded as a finding. Its letter covers the `.cmd` case of npm and npx, but the same reasoning applies here. I judge it justified and non-blocking. The owner should confirm that this reading of N5 is acceptable, and fixing NB-0033 should restore the assertion.

## Process checks

- Order: tests were committed before code. J1: 1e71d54 then 24902aa. J2: 2df8e10 then 44322ee. J3: 97ddcd3 then the workflow 4d05f7d.
- Tests changed after their commit: `node_real.rs` (515b986) is named in the report. `registry.rs` was changed in 2df8e10 after 1e71d54 and is not named in the report; the diff is rustfmt line wrapping only, with no assertion changed (notebook candidate).
- No decision changed. The mission file changed only in `status` and `Log`.
- Every touched file is within `touches`, apart from the `work/` process files.
- No `Cargo.toml` or `Cargo.lock` change, so no new dependency. `examples/` is untouched. No secret in the diff: digests only, and no archive was committed.

## Findings

None blocking.

## Notebook candidates

1. `crates/codebase/tests/registry.rs` was rewrapped by rustfmt in 2df8e10, after its commit in 1e71d54, and the report does not name it. The change is harmless, but the rule asks for it to be named.
2. `tool_cli.rs:476-515`: the J2 test asserts that the lock is absent. It does not cover an existing `codebase.lock` that must stay byte-identical. My attack shows that case holds, and a regression test for it would be cheap.
3. N5 scope, Windows `exec --strict -- node` (NB-0033 and NB-0045): the owner should confirm the extended reading of N5. The `cfg!(windows)` branch in `node_real.rs` must go once the `--strict` allowlist keeps `SystemRoot`.
4. Behaviour change: `tool add` of a tool already locked and pinned with a tar.xz artifact used to print "already pinned and locked; nothing written" with exit 0. It now exits 1 with CBK-0490. This is reasonable, but it is not mentioned in `docs/cli.md`.
5. Node 26 no longer ships corepack. `bins = ["node", "npm", "npx"]` is already right for that, and the README says so. Keep it in mind for a future pnpm or yarn mission.
