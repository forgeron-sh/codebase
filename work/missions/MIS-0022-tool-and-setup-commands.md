+++
id = "MIS-0022"
title = "The commands: `tool add`, `tool outdated`, `setup`, `install --frozen`"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0021"]
decided = ["DEC-0018", "DEC-0019", "DEC-0039"]
touches = ["crates/codebase/", "crates/codebase-tools/", "crates/codebase-fetch/", "crates/codebase-store/", "Cargo.toml", "Cargo.lock", "tests/fixtures/toolcli/", "tests/expect/toolcli/", "docs/tools.md", "docs/store.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

The pieces of INI-0003 become commands a person or a CI job can run: `codebase tool add` writes a tool into the contract and its lock entry; `codebase tool outdated` lists newer versions; `codebase setup` and `codebase install --frozen` put every tool of the contract in the store, from the lock, and nothing else. After this mission a repository can pin a tool and a clone can install exactly it.

## Why

`design/05` §4 and §5: versions are exact in `codebase.toml`, aliases are accepted only by `tool add`, which resolves and writes the exact version; an install verifies against the lock, always, and `--frozen` never changes it. Until now the lock could be read and checked (MIS-0019) and a tool installed (MIS-0021), but nothing produced an entry.

## Constraints

- Commands, in `crates/codebase`, following the style, exit codes and `--format` options of the existing commands (read `crates/codebase/src/main.rs`, `docs/cli.md` if it exists, and the way `check` and `update` report; do not invent a new convention):
  - `codebase tool add <name>@<version>`: `<name>` has a manifest at `tools/<name>.toml` (the path `codebase check` already uses, MIS-0019); the version is exact, or `latest` when the manifest's `[versions].source` is `github-releases` (resolved from the releases API's latest non-prerelease, never a draft). Other aliases (`lts`, a range) and `latest` for `json-index` or `git-tags` are refused with a message saying that only an exact version works for that source in this version. The command adds the exact version to `[toolchain.tools]` of `codebase.toml`, creates the lock entry for each platform of `[toolchain] platforms` that the manifest lists (MIS-0020 `create_entry`: download, hash, checksum file), writes both, and says which platforms the manifest does not cover (`design/05` §9, musl). A platform whose download or checksum fails stops the command with nothing written. A tool already present at that version is a no-op saying so; at another version it is replaced.
  - `codebase tool outdated`: for each tool of the contract whose source is `github-releases`, the newest non-prerelease version, and whether it differs from the pin; a tool of another source is listed as "not checked: source not supported yet". Read-only, no file written. A result cached for 24 hours under `$CODEBASE_HOME` is allowed; if cached, say so.
  - `codebase setup` (and `codebase install` as its alias with the same flags): installs every tool of `[toolchain.tools]` for the current platform from the lock (`codebase_store::install`). `--frozen`: the lock is never written, and a tool or platform missing from the lock is an error naming it (`frozen` of MIS-0019), in CI mode no prompt and no network beyond the downloads of the lock's URLs. `--offline` and `CODEBASE_OFFLINE=1` as in MIS-0021. `--platform <id>` installs for another platform (for caches). Entries `tofu` are installed with the `info` finding of MIS-0019, or refused when `[policy.tools] allow_tofu = false`.
- Writing `codebase.toml` keeps the file's comments and order (use the editing the existing code already uses for the contract, as `codebase update` does; if there is none, stop and ask: do not rewrite the file from the model).
- Resolution of `github-releases` reads `[versions].repo` and uses the API base URL from an option and the environment variable `CODEBASE_GITHUB_API` (default `https://api.github.com`), so that tests use a local server through the loopback transport of MIS-0020. No token is read or sent in this mission (anonymous requests; a rate-limit response is an error saying so).
- Exit codes and messages: DEC-0039; the command says what it did and what it did not.
- Error codes from the first free `CBK-` number after `codebase-store` (grep the crates and `docs/*.md` at launch), each described once in `docs/tools.md` or `docs/store.md`.
- Rust rules of `AGENTS.md`. No new third-party dependency; if a JSON parser is needed and none is in the workspace, `serde_json` already pinned in `Cargo.lock` may be used.

## Spikes

None.

## Out of scope

Resolution for `json-index` and `git-tags` and alias `lts`. A GitHub token and private tools. `codebase exec`, PATH, shims, `doctor` (MIS-0023). `tool remove` and `tool update`. Writing manifests. Mirrors. Renovate integration.

## Context

`design/05` §3 to §5, §7 to §9; `design/02` §3.6; MIS-0018 to MIS-0021 and their docs (`docs/tools.md`, `docs/fetch.md`, `docs/store.md`); `crates/codebase/src/main.rs`, `tool_check.rs`, `update.rs`; DEC-0018, DEC-0019, DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `tool add` pins and locks | `cargo nextest run -p codebase --test tool_cli`: against a local server (releases API, artifacts, checksum file), `tool add acme@1.2.0` and `tool add acme@latest` write `[toolchain.tools]` (comments of the file kept) and a lock entry per platform listed by the manifest, the expected output is `tests/expect/toolcli/add-*.txt`; a failing checksum, a refused alias and a platform the manifest lacks give their messages and write nothing; adding twice is a no-op; `codebase check` on the result is clean |
| J2 | `setup` installs exactly the lock | `cargo nextest run -p codebase --test setup`: a repository with two tools installs both into a temporary `CODEBASE_HOME`; a second run does no network access; `--offline` works from the kept downloads and fails with the named error without them; `--platform` installs the other platform; a `tofu` entry is installed with the info and refused under `allow_tofu = false` |
| J3 | `--frozen` and CI mode never change anything | `cargo nextest run -p codebase --test frozen_ci`: with `--frozen` and a tool missing from the lock, the exit code is the error one and the message names the tool and platform; `codebase.toml` and `codebase.lock` are byte for byte unchanged after every `setup`, `outdated` and failed `add`; `tool outdated` shows a newer version, an equal one, an unsupported source and a cached answer; the full `cargo nextest run --workspace --locked`, clippy, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

The contract file cannot be edited while keeping its comments with the code that exists. The releases API needs more than the fields `tag_name`, `prerelease` and `draft` to answer `latest`. A decision about exit codes does not follow from the existing commands: record it and ask.

## Log
