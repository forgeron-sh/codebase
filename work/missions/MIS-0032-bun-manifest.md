+++
id = "MIS-0032"
title = "The Bun manifest, its versions read from tags `bun-v<version>`"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0031"]
decided = ["DEC-0018", "DEC-0019", "DEC-0035", "DEC-0039", "DEC-0046"]
touches = ["registry/", "schema/codebase-tool-manifest-1.json", "crates/codebase-tools/", "crates/codebase-store/", "crates/codebase/src/tool_common.rs", "crates/codebase/src/tool_add.rs", "crates/codebase/src/tool_outdated.rs", "crates/codebase/tests/", "tests/fixtures/", "tests/expect/", ".github/workflows/tools-real.yml", "docs/tools.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

Codebase ships `registry/tools/bun.toml`, written from Bun's GitHub releases and checked against the real archives of every platform of the contract. A `git-tags` version source can name its tag template (`tag = "bun-v{version}"`), so `codebase tool add bun@latest` and `codebase tool outdated` find Bun's newest release and never one of the repository's other tags. A repository that copies the manifest into `tools/` installs and runs Bun through `tool add`, `setup`, `exec` and a `codebase run` task on Linux, macOS and Windows, which CI proves with the real downloads.

## Why

INI-0003's exit criterion names "own Node/Bun"; Node is MIS-0029. Bun's releases are tagged `bun-v<version>`, its repository also holds other tags (`v0.1.1`, `canary`, `bun-build-8`...), and the GitHub API is not reachable from every environment (not from the agents' one). MIS-0031 wrote the tag-template matching in `codebase-store` but no manifest can name a template: against the real repository, `latest` without one answers `0.1.1` (NB-0048, NB-0049).

Facts read by the orchestrator on 2026-11-30 (the coder re-reads every one of them from the primary source): the newest tag is `bun-v1.4.5`; `https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/SHASUMS256.txt` lists, besides `-profile` builds, `bun-darwin-aarch64.zip`, `bun-darwin-x64.zip`, `bun-darwin-x64-baseline.zip`, `bun-linux-x64.zip`, `bun-linux-x64-baseline.zip`, `bun-linux-x64-musl.zip`, `bun-linux-x64-musl-baseline.zip`, `bun-linux-aarch64.zip`, `bun-linux-aarch64-musl.zip`, `bun-windows-x64.zip`, `bun-windows-x64-baseline.zip`, `bun-windows-aarch64.zip` (and freebsd and android builds); `SHASUMS256.txt.asc` exists; `bun-linux-x64.zip` holds `bun-linux-x64/bun` and its SHA-256 matches its line. Release downloads from `github.com/.../releases/download/` work from the agents' environment; `api.github.com` and `/releases/latest` do not.

## Constraints

- **B1, the tag template.** `[versions] source = "git-tags"` takes an optional `tag` key with exactly one `{version}` (the same rule as `github-releases`' `tag`), in the model, the parser and `schema/codebase-tool-manifest-1.json` (regenerated the way the schema is generated, not edited by hand; an optional key added, nothing removed: manifests valid before stay valid). The commands pass it to the matching MIS-0031 wrote (`crates/codebase/src/tool_common.rs`, where `None` is passed today). Without `tag`, behaviour is unchanged. Tests: a local bare repository holding `v0.1.1`, `canary`, `bun-build-8`, `bun-v1.4.4`, `bun-v1.4.5`, `bun-v1.5.0-canary.1`: with the template, `latest` is `1.4.5` and `tool outdated` compares against it; without it, the behaviour of MIS-0031 (whole tags); a template with no or two `{version}` is a manifest error with the existing codes.
- **B2, the manifest.** `registry/tools/bun.toml`, schema 1, for every platform of the `Platform` enum Bun publishes a zip for (`darwin-arm64` from `aarch64`, `darwin-x64`, `linux-x64-gnu`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl`, `windows-x64`, `windows-arm64` if published), `source = "git-tags"`, `url = "https://github.com/oven-sh/bun.git"`, `tag = "bun-v{version}"`, `[verify] checksums` from `SHASUMS256.txt` of the same tag. No `provenance` (the PGP signature is not verified, NB-0018). **Baseline or not, x64**: the owner's standing instruction is the most conservative choice that works cleanly. Use the `-baseline` x64 assets (they run on every x64 CPU) unless a primary source of Bun (release notes or docs, cited with URL and date) says the non-baseline asset runs on every x64 CPU Bun supports; record which and why in the README. No `-profile`, freebsd or android builds.
- **B3, the evidence.** `registry/tools/README.md` gains a Bun section like Node's: the primary sources and their date; for each platform the asset, its line in `SHASUMS256.txt` and the path of `bun` (`bun.exe`) inside the zip, read from the real archives of two versions (1.4.5, or the newest on the coder's day, and one older minor line); anything not checked written as unverified. Its stale sentence that `latest` is not supported for `json-index` (NB-0048) is corrected. Downloads to a scratch directory outside the repository; no archive committed. An offline test checks the URL and `bin_path` of every platform at one version against a hand-written table in `tests/expect/` and a fixture copy of that version's `SHASUMS256.txt`, as MIS-0029 did for Node.
- **B4, the real downloads in CI.** A test gated by `CODEBASE_NETWORK_TESTS=1`, like `node_real`, in a temporary repository: `tool add bun@latest` resolves through `git ls-remote` to a `1.x.y` at least the version of B3 (never `0.1.1`), then `tool add bun@<the B3 version>` for every platform, `setup` for the host, `exec -- bun --version` prints that version, `exec --strict -- bun -e "console.log(crypto.randomUUID())"` prints a UUID, a `codebase run` task runs `bun -e` under the strict environment, and `setup --frozen --offline` passes. The `tools-real` workflow runs it on the three systems (its path filter extended to the new test and `registry/tools/bun.toml`).
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. Owner's standing instruction: the most conservative choice where this contract leaves room; Windows is not a priority but must not regress. CI portability lessons of MIS-0026 to MIS-0031; `cargo fmt --all` before every push.

## Spikes

None beyond the facts above.

## Out of scope

Verifying `SHASUMS256.txt.asc` (NB-0018). The other items of NB-0049 (index memory, versions above `u64`, build metadata characters, `list_tag_names` doc comment). A timeout for `git ls-remote` (NB-0048). pnpm, yarn. How a repository receives the registry's manifests.

## Context

NB-0018, NB-0048, NB-0049; `registry/tools/node.toml` and `README.md` (MIS-0029, the model to follow); `crates/codebase-tools/src/model.rs` (`Versions`), `parse.rs`; `crates/codebase-store/src/latest.rs` (`latest_in_tags`); `crates/codebase/src/tool_common.rs`; `crates/codebase/tests/node_real.rs`, `registry.rs`; `.github/workflows/tools-real.yml`; `docs/tools.md`; how `schema/` is generated (grep `xtask` for `schema`); MIS-0029 and MIS-0031 (Logs and reviews).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a `git-tags` source names its tag template | `cargo nextest run -p codebase-tools -p codebase-store` and `-p codebase --test tool_cli`: the bare repository of B1 gives `1.4.5` with the template and the MIS-0031 behaviour without it; bad templates refused; the schema regenerated and an existing manifest without `tag` still valid (fails before: the key is refused) |
| J2 | the Bun manifest and its evidence | `registry/tools/bun.toml` and the README as B2 and B3; `cargo nextest run -p codebase --test registry` matches the hand-written table and the fixture `SHASUMS256.txt` |
| J3 | Bun installs and runs from the real downloads on three systems | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test bun_real` passes locally on Linux and in `tools-real` on Linux, macOS and Windows (B4); `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

Bun publishes no zip for a platform the README must list; the archive of a platform puts `bun` where one `bin_path` cannot name it; adding `tag` needs a key removed or renamed in the schema; `exec --strict -- bun` fails on a system and the cause is outside the touches (record it as a finding, as MIS-0029 did, and ask).

## Log

- 2026-11-30, coder: started on `claude/mis-0032-bun`. No spike. Facts re-read from the primary sources: `git ls-remote --tags --refs https://github.com/oven-sh/bun` lists 268 tags, the newest release `bun-v1.4.5`, besides `v0.1.1`, `canary`, `bun-build-8` and others; `SHASUMS256.txt` of `bun-v1.4.5` and `bun-v1.3.14` read; the archives of both checked (README).
- 2026-11-30, coder: J1, J2, J3 done; CI green on the three systems at 5fd4d25 (`check`, `node`, `bun`). x64 uses the `-baseline` assets (README). Findings in NB-0050. Report in `work/runs/MIS-0032/report.md`. Status `review`.
- 2026-11-30, coder: fix round 1 (review 405c6ba). B-1: the README no longer says `bun_real` ran on the coder's machine; it ran in CI only (jobs 142079203046, 142079202404, 142079202937), and locally only `latest` resolved and `--version` was run by hand. N-1 added to NB-0050. `work/runs/MIS-0032/fix-round-1.md`. Status stays `review`.
- 2026-11-30, orchestrator: done. The fresh review (`work/runs/MIS-0032/review.md`, 405c6ba) was not valid on one blocking finding (B-1: the README claimed `bun_real` ran on the coder's machine); fixed in round 1 (b7dbbbb, the README and the Log only) and checked by the orchestrator, not re-reviewed. J3's "passes locally on Linux" is not met: the agents' environment re-signs github.com through a TLS proxy that Codebase does not trust (no custom CA bundle, NB-0050); the Linux CI runner proves it instead, accepted by the orchestrator under the owner's standing delegation. The licence question (Bun's binary statically links LGPL libraries) breaks no rule: the AGENTS.md rule covers Codebase's own dependencies (reviewer's reading, same as the orchestrator's); left to the owner in NB-0050. CI green on the three systems at b7dbbbb (`check`, `node`, `bun`).
