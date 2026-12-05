+++
id = "MIS-0029"
title = "The first real tool manifest: Node.js, checked against its primary source"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0028"]
decided = ["DEC-0018", "DEC-0019", "DEC-0035", "DEC-0039"]
touches = ["registry/", "crates/codebase/", "crates/codebase-tools/", "crates/codebase-fetch/", "tests/fixtures/", "tests/expect/", ".github/workflows/", "docs/tools.md", "docs/cli.md", "docs/store.md"]
risk = "T1"
needs_owner = []
+++

## Objective

Codebase ships its first real tool manifest, `registry/tools/node.toml`, written from nodejs.org and checked against the real archives of every platform of the contract. A repository that copies it into `tools/` installs and runs Node, npm and npx through `codebase tool add`, `setup` and `exec` on Linux, macOS and Windows, which CI proves with the real downloads. `codebase tool add` no longer locks an artifact that `setup` cannot install.

## Why

INI-0003's exit criterion is "`codebase setup/exec/run` with own Node/Bun" and the switch of Forgeron. Every tool test so far uses a made-up tool served by a loopback server (`design/12` §3.3: real asset names "are checked against primary sources in a later mission"). DEC-0019 says a real manifest is written only from primary sources, never from memory.

A spike run by the orchestrator on 2026-11-30 (Linux x64 glibc only, a scratch repository) found:

- With a manifest using the `tar.xz` archives, `codebase tool add node@24.22.3` locked all seven platforms with the digests of `https://nodejs.org/dist/v24.22.3/SHASUMS256.txt`, and `codebase setup` then failed with CBK-0490 (`tar.xz` is not supported, NB-0022). A lock was written that no machine can install from.
- With the `tar.gz` and `zip` archives, `tool add`, `setup`, `exec -- node --version` (v24.22.3), `exec -- npm --version` and `exec -- npx --version` (11.19.1, through the links of `bin/`), `exec --strict` and `setup --frozen --offline` all passed.
- The archive of `linux-x64` has `node-v24.22.3-linux-x64/bin/node` and the links `bin/npm`, `bin/npx`, `bin/corepack` into `lib/node_modules/`. The macOS and Windows layouts were not looked at.

## Constraints

- **N1, the manifest.** `registry/tools/node.toml`, schema 1, for every platform of the `Platform` enum that nodejs.org publishes an archive for (the libc-specific ones; not `linux-x64` or `linux-arm64` "either libc") (no `linux-arm64-musl` unless nodejs.org/dist publishes one; say which in the README). Versions from `https://nodejs.org/dist/index.json` (`source = "json-index"`, `path = "version"`; the entries are `v`-prefixed, and the manifest must give the right URL for an exact version written without the `v`). `tar.gz` on Unix, `zip` on Windows, never `tar.xz`, `7z`, `msi` or `pkg`. `[verify] checksums` from `SHASUMS256.txt` of the same version. No `provenance`: the PGP signature of `SHASUMS256.txt.asc` is not verified by Codebase yet (NB-0018), and a declared kind that nothing checks would print as unverified on every install.
- **N2, the evidence.** `registry/tools/README.md` says, for each manifest: the primary sources read (URLs) and the date; for each platform, the asset name, its line in `SHASUMS256.txt`, and the path of `node` (or `node.exe`) and of `npm`/`npx` inside the archive, read from the real archive of two versions: 24.22.3 and the newest LTS of `index.json` on the day the coder reads it. Anything not checked is written as unverified, never assumed. Downloads go to a scratch directory outside the repository; no archive is committed.
- **N3, the offline check.** A test parses every manifest under `registry/tools/` with `codebase_tools::parse`, and for `node.toml` checks the URL and `bin_path` it gives for each platform at 24.22.3 against an expected table in `tests/expect/` written by hand from N2 (not generated from the code), and the `SHASUMS256.txt` line format against a fixture copy of the real file of 24.22.3 (`tests/fixtures/`, a text file of digests and names, a few KiB, no archive).
- **N4, `tool add` refuses what `setup` cannot install.** When an artifact of a platform being locked has an `archive` that `codebase-fetch` cannot extract (today `tar.xz`), `tool add` refuses before writing anything, with a DEC-0039 error naming the platform, the archive kind and the fix (another archive of the vendor), exit 1. The set of extractable kinds lives in one place, shared with the extractor, so that supporting `tar.xz` later changes one line. `tool outdated` and `setup` keep their behaviour. A new error code, if needed, is the first free `CBK-` number (the highest so far is CBK-0538). Test: a fixture manifest with a `tar.xz` artifact, through `tool add`, refused, `codebase.toml` and `codebase.lock` unchanged byte for byte (fails before: exit 0 and a written lock).
- **N5, the real downloads in CI.** A test gated by `CODEBASE_NETWORK_TESTS=1` (skipped, with a message, otherwise) copies `registry/tools/node.toml` into a temporary repository with `allow_tofu = true`, runs `tool add node@24.22.3` for every platform of the manifest, `setup` for the host, `exec -- node --version` (prints `v24.22.3`), `exec -- npm --version` and `exec -- npx --version` (exit 0, same version on both), `exec --strict -- node -e "..."` (the executable path is in the store), and `setup --frozen --offline` (exit 0, nothing downloaded). `CODEBASE_HOME` is inside the temporary directory. A CI job runs it on the three systems of `ci.yml`, on pushes to `main` and on pull requests that touch `registry/`, `crates/codebase-fetch/` or `crates/codebase-store/`, never on a schedule the owner did not ask for. On Windows, `npm` and `npx` are `.cmd` files: if `exec` cannot start them, that is a finding written in the report and the notebook, not a change of `exec` in this mission; the test then checks `node --version` only on Windows and says why.
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0028: items used only by Unix tests are gated, generous time bounds, temporary directories only, no `#!/bin/sh`.

## Spikes

None beyond the orchestrator's (Why). If the macOS or Windows archive layout makes a single `bin_path` per artifact impossible, stop (Stop when).

## Out of scope

- Bun: its releases are on GitHub, which this environment cannot reach for `oven-sh/bun`; it is MIS-0030, written when the owner gives that access.
- Verifying `SHASUMS256.txt.asc` against the Node release keys (NB-0018): a `full` lane mission of its own.
- `tar.xz` extraction (NB-0022).
- `latest` and `tool outdated` for `json-index` sources (`index.json` lists prereleases first: choosing "latest" needs a rule). Written to the notebook.
- How a repository gets the manifest (copy, a layer, an official registry repository): a decision for later. This mission only ships the file and says in `registry/tools/README.md` to copy it into `tools/`.
- pnpm, yarn, corepack as their own tools.

## Context

`design/05-toolchains.md` §2, §3, §5; DEC-0018, DEC-0019, DEC-0035; NB-0018, NB-0022, NB-0031, NB-0033; `crates/codebase-tools/src/model.rs`; `crates/codebase/src/tool_add.rs`; `crates/codebase-fetch/src/extract/`; `tests/fixtures/toolcli/` (the made-up `acme` tool, for the shape of a test); MIS-0020 to MIS-0023 (Logs).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the Node manifest and its evidence | `registry/tools/node.toml` and `README.md` as N1 and N2; `cargo nextest run -p codebase --test registry` parses every manifest and matches the hand-written table of URLs and `bin_path` at 24.22.3 for each platform, and the fixture `SHASUMS256.txt` (N3) |
| J2 | `tool add` refuses an artifact `setup` cannot install | `cargo nextest run -p codebase --test tool_cli`: the `tar.xz` fixture is refused with the error of N4, exit 1, contract and lock unchanged byte for byte (fails on the code before) |
| J3 | Node installs and runs from the real downloads on three systems | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real` passes locally on Linux and in the new CI job on Linux, macOS and Windows (N5); `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

nodejs.org does not publish a `tar.gz` or `zip` for a platform the README must list as supported; the archive of a platform puts `node` where one `bin_path` cannot name it; nodejs.org cannot be reached from the coder's environment; N4 needs the manifest schema to change.

## Log
- 2026-11-30, coder: started on `claude/mis-0029-node-manifest` from 05a82a5. No spike of its own (the orchestrator's is in Why); the primary sources were read first: `https://nodejs.org/dist/index.json` (newest LTS that day: v26.13.1 "Lithium", 2026-11-10), `SHASUMS256.txt` of v24.22.3 and v26.13.1, and the 14 `tar.gz`/`zip` archives of the seven platforms nodejs.org/dist publishes (`linux-x64-musl` included, no `linux-arm64-musl`), each checked against its line with `sha256sum -c` and listed. One `bin_path` per artifact names `node` on every platform (`node-v<version>-<os>-<arch>/bin/node`, `.../node.exe` at the top of the Windows folder): no stop condition met.
- 2026-11-30, coder: J1 (1e71d54 tests, 24902aa), J2 (2df8e10 tests, 44322ee), J3 (97ddcd3 test, 4d05f7d workflow, 515b986 test fixed after CI: `exec --strict -- node` aborts on Windows, asserted as a finding, NB-0033/NB-0045). CBK-0490 reused for the refusal of `tool add`. Network test green on Linux (local, CI) and macOS (CI). Report in `work/runs/MIS-0029/report.md`, notebook NB-0045. Status `review`.
- 2026-11-30, reviewer (fresh, light lane, `work/runs/MIS-0029/review.md`, afa53bb): valid, no blocking finding. fmt, clippy clean; nextest 1098 passed, 9 skipped; `node_real` passes on real nodejs.org (36 s, Linux) and in `tools-real` on the three systems at 62d68fd; the J2 test fails on the code before the fix. Attacks: `tool add` wrote nothing in every mixed, multi-platform, existing-lock and `latest` case; all 14 archives of v24.22.3 and v26.13.1 re-downloaded, sums and layouts match the manifest and the hand-written table. The Windows narrowing of 515b986 judged a documented narrowing, not a weakened assertion; the owner's reading of N5 on it is asked in NB-0046.
- 2026-11-30, orchestrator: done. Notebook: NB-0045 (coder) and NB-0046 (review candidates).
