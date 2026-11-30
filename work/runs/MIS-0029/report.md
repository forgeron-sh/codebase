# MIS-0029 report (coder)

Branch `claude/mis-0029-node-manifest`, from the contract at 05a82a5. Pull request #51 (draft).

## What was built

**The manifest and its evidence (J1).** Before any file was written, the primary sources were read on 2026-11-30: `https://nodejs.org/dist/index.json` (newest LTS that day: v26.13.1 "Lithium"; first entry an alpha, v27.0.0-alpha.0.2.0), the directory listing and `SHASUMS256.txt` of v24.22.3 and v26.13.1, and the 14 `tar.gz`/`zip` archives of the seven platforms nodejs.org/dist publishes, downloaded to a scratch directory outside the repository, each checked with `sha256sum -c` against its line (all OK) and listed. nodejs.org publishes `linux-x64-musl` (so the manifest has seven platforms) and no `linux-arm64-musl`. Every archive has one top folder named like the archive; `node` is `bin/node` (macOS, Linux) or `node.exe` at the top (Windows), with `npm`/`npx` next to it (links into `lib/node_modules/npm/bin/` on Unix, `npm.cmd`/`npx.cmd` on Windows). One `bin_path` per artifact works: no stop condition was met.

`registry/tools/node.toml` has three artifacts (glibc and macOS `tar.gz` through `{os}-{arch}`; musl `tar.gz` through `{libc}`; Windows `zip` with `os = { windows = "win" }`), versions from `index.json` (`path = "version"`, URLs written `v{version}` so an exact version is given without the `v`), checksums from `SHASUMS256.txt`, no provenance. `registry/tools/README.md` lists the sources, the date, each asset, its checksum line for both versions, the paths inside the archives, and what is unverified.

`crates/codebase/tests/registry.rs` parses every `*.toml` of `registry/tools/`; compares URL, archive and `bin_path` of each of the eight concrete platforms at 24.22.3 with `tests/expect/registry/node-24.22.3.txt` (written by hand from the evidence; it says `linux-arm64-musl` has none); checks the manifest lists exactly the table's platforms; checks the line format of the fixture copy of the real `SHASUMS256.txt` (`tests/fixtures/registry/node-v24.22.3-SHASUMS256.txt`, 3171 bytes) and that each asset is on one line with the table's digest; and runs `codebase_fetch::create_entry` against that fixture through an in-memory transport: with a made-up archive the error is CBK-0472 naming the table's digest, which shows the real reader finds the one line of each artifact. One more test: `tool add node@v24.22.3` is refused (CBK-0500, exit 1) before any request.

**`tool add` refuses what `setup` cannot install (J2).** `codebase_fetch::EXTRACTABLE` (`[TarGz, Zip, None]`) and `can_extract` are the one list; `extract` refuses a kind outside it as before (CBK-0490, same text for `tar.xz`), and `tool add` checks every platform being locked after the coverage check and before reading the lock or downloading anything: one CBK-0490 error per platform, naming the platform, the archive kind, the kinds that are extracted, and the fix (another archive of the vendor, or the platform left out of `[toolchain] platforms`), exit 1, "nothing was written". Supporting `tar.xz` later adds it to `EXTRACTABLE` (plus the decoder in the `unpack` arm). `setup` and `tool outdated` are unchanged. `docs/cli.md` says so.

**Real downloads (J3).** `crates/codebase/tests/node_real.rs`, skipped with a message unless `CODEBASE_NETWORK_TESTS=1`: a temporary repository and `CODEBASE_HOME` under `CARGO_TARGET_TMPDIR`, `registry/tools/node.toml` copied into `tools/`, a contract listing the seven platforms with `allow_tofu = true`; `tool add node@24.22.3` (each lock entry `checksums:sha256sum`, URL on nodejs.org), `setup`, `exec -- node --version` = `v24.22.3`, `exec -- npm --version` and `exec -- npx --version` = `11.19.1` (the npm of v24.22.3 in `index.json`), `exec -- node -e` printing an `execPath` inside the store, `exec --strict -- node -e` the same (not on Windows, below), and `setup --frozen --offline` with `HTTPS_PROXY` pointed at a closed loopback port and the kept downloads unchanged. Workflow `.github/workflows/tools-real.yml` runs it on the three runners of `ci.yml`, on pushes to `main` and on pull requests touching `registry/**`, `crates/codebase-fetch/**`, `crates/codebase-store/**`, and also the test file and the workflow itself; no schedule. `docs/tools.md` has a section on `registry/tools/`.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 manifest and evidence (N1, N2, N3) | `cargo nextest run -p codebase --test registry` (6 tests) | pass; failed before the manifest existed (1e71d54) |
| J2 `tool add` refuses an unextractable artifact (N4) | `cargo nextest run -p codebase --test tool_cli`, `an_artifact_setup_cannot_extract_is_refused_with_both_files_unchanged` | pass; on the code before (tests at 2df8e10, run before 44322ee) it failed: exit 0, "locked in codebase.lock for darwin-arm64, linux-x64-gnu, windows-x64" |
| J3 real downloads (N5) | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real` | pass locally on Linux x64 (about 37 s); CI `tools-real` at 4d05f7d: Linux pass, macOS pass (14.6 s), Windows fail on `exec --strict` only (below); 515b986 handles it |
| J3 the rest | fmt, clippy, `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check` | clean (see Tests) |

## Tests

- `cargo fmt --all -- --check`: clean. `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 1098 run, 1096 passed, 9 skipped, 2 failed: the two `xtask::j2` tests that call `cargo deny`, which was not installed at that time; after installing cargo-deny 0.21.0 both pass. The `/etc/passwd` test expected to fail in this container did not fail in this run.
- `cargo deny check`: advisories, bans, licenses, sources ok. `cargo xtask lint-selftest`: passed. `cargo xtask shop --check`: exit 0. `cargo run -p codebase -- check`: 0 errors, 0 warnings, 1 info. `--delegates` needs gitleaks, not installed here: left to CI.

## Decisions where the contract left room

- Error code: CBK-0490 reused, no new code. It already means "this archive kind cannot be extracted" and is what `setup` prints for the same entry. Its constant keeps the name `XZ_UNSUPPORTED`.
- Where the refusal sits: after the version is known (templates need it) and the coverage check, before the lock is read and before any download. `latest` of a GitHub source is still resolved first (one API request).
- One error per refused platform, all reported; key `artifact.archive` (the index of the `[[artifact]]` is not exposed by `codebase-tools`).
- The musl artifact uses `{libc}`, Windows uses `os = { windows = "win" }`; `bins = ["node", "npm", "npx"]` (informative: `exec` puts the directory of `bin_path` on PATH).
- Workflow triggers: the three paths of N5, plus the test file and the workflow file. Named `tools-real` with a job `node`, so that Bun (MIS-0030) can be a second job.
- The npm version asserted is `11.19.1`, from `index.json`, besides npm and npx being equal.

## Windows: `exec --strict -- node` aborts (finding, not fixed)

CI job 141975092853 (windows-2025, 4d05f7d): `tool add`, `setup`, `node --version`, `npm --version` and `npx --version` (through `npm.cmd` and `npx.cmd`, which `exec` starts fine) passed; `exec --strict -- node -e ...` exited 134 with "Assertion failed: ncrypto::CSPRNG(nullptr, 0)" in `node::InitializeOncePerProcess`. The allowlist of `--strict` is the same on every system (`docs/exec.md`) and keeps no `SystemRoot` or `WINDIR` (NB-0033); the most likely cause, not proven (no Windows machine here), is that Node cannot seed its random generator without them. N5 says a Windows `exec` limit is a finding, not a change of `exec` in this mission, and the allowlist is a documented contract shared with `codebase run`: `exec` was not changed. The test was fixed after its commit (97ddcd3, fixed in 515b986): the `execPath` check now also runs without `--strict` on every system, and on Windows the strict run asserts the abort as it is (non-zero exit and `CSPRNG` on stderr), with a comment, so the test fails, and the full check is restored, the day `--strict` keeps what Windows needs. Written in NB-0045 and `registry/tools/README.md`.

## Not done, findings

- macOS and Windows run only by CI; `darwin-x64`, `linux-x64-musl`, `linux-arm64-gnu` and `windows-arm64` binaries were listed, never run.
- The PGP signature of `SHASUMS256.txt` is not verified (NB-0018), by Codebase or by the coder.
- NB-0045 (new): `latest`/`outdated` for `json-index` need a rule (prereleases first, the `v`); `setup` without `--frozen` still locks a `tar.xz` tool before failing; CBK-0490's name and `docs/fetch.md` (outside the paths) still speak of `tar.xz` only; the Windows `--strict` abort; `node_real` runs inside nextest's 300 s termination (37 s here, 15 s on macOS CI).
- Nothing set `blocked`.
