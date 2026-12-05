+++
id = "MIS-0031"
title = "Every version source resolves `latest`; `setup` never locks what it cannot install"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0029"]
decided = ["DEC-0019", "DEC-0032", "DEC-0039", "DEC-0046"]
touches = ["crates/codebase/src/tool_add.rs", "crates/codebase/src/tool_outdated.rs", "crates/codebase/src/tool_common.rs", "crates/codebase/src/setup.rs", "crates/codebase/tests/", "crates/codebase-fetch/", "crates/codebase-store/", "crates/codebase-tools/", "crates/codebase-vcs/", "tests/fixtures/", "tests/expect/", "docs/cli.md", "docs/store.md", "docs/tools.md", "docs/fetch.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase tool add <tool>@latest` and `codebase tool outdated` work for the three version sources of the manifest format, not only `github-releases`: `json-index` (Node's `index.json`) and `git-tags` (the tags of a git repository, read with `git ls-remote`). `codebase setup` refuses, before writing anything, a tool whose artifact it cannot extract, as `tool add` does since MIS-0029. The small leftovers of the MIS-0029 review are closed.

## Why

NB-0045 and NB-0046, from MIS-0029: `tool add node@latest` is refused (CBK-0500) and `tool outdated` prints "not checked" for Node, so a repository that pins Node cannot learn it is behind; `setup` without `--frozen` still writes a lock for a `tar.xz` tool and then fails on extraction, the state MIS-0029 removed from `tool add`. Bun (the next manifest) publishes its versions as git tags `bun-v<version>`; the GitHub API is not reachable from every environment (it is not from the agents' one), so a `git-tags` source that resolves `latest` with `git ls-remote` is the robust path for it.

## Constraints

- **V1, which version is "latest".** One rule for every source, written in `docs/tools.md`: the highest version by semantic-version precedence among the versions that are exact by the rule of the lock (`docs/cli.md`) and have no pre-release part (no `-` after the core numbers); build metadata (`+`) is ignored for ordering and a version that has it is not chosen when an equal one without it exists. A leading `v` in the source is removed (`v24.22.3` is `24.22.3`); nothing else is rewritten. A source with no version passing the rule is an error (DEC-0039) naming the source, not a silent "up to date". Tests: a fixture `index.json` whose first entries are alphas and release candidates gives the newest stable; equal versions with and without build metadata; an empty or all-pre-release source.
- **V2, `json-index`.** The document at `url` is fetched with the transport `tool add` already uses (the test loopback variable `CODEBASE_TEST_LOOPBACK` included), within a size limit of its own (a constant, an error that names it when hit; Node's `index.json` is about 0.3 MB on 2026-11-30, so 8 MiB is ample), parsed as a JSON array of objects whose `path` key is a string version (a missing key or a non-string value in an entry is skipped and counted; a document that is not such an array is an error). `path` is a top-level key name; a dotted path is not supported and the docs say so. `tool outdated` caches the answer as it caches the GitHub one (same place, same lifetime).
- **V3, `git-tags`.** `git ls-remote --tags --refs <url>` through the existing git subprocess helper (DEC-0046), with the timeout and environment that helper already applies; the tags are matched against the manifest's tag template if it has one (`tag = "bun-v{version}"`), else taken whole; peeled `^{}` lines are ignored. `https://` URLs only, as the schema already says. Tests use a local bare repository created in the test's temporary directory (a `file://` URL is allowed only under the test loopback variable, exactly as the loopback transport is), never the network.
- **V4, `setup` refuses before writing.** `codebase setup` without `--frozen`, for a tool the lock lacks, checks every platform it is about to lock against `codebase_fetch::EXTRACTABLE` before any download or write, with the error `tool add` gives (CBK-0490); `codebase.toml` and `codebase.lock` stay byte for byte. Test: a contract that pins the `acme-xz` fixture with no lock, through `setup`: exit 1, no lock, no request.
- **V5, the review leftovers.** The J2 test of `tool add` also checks that an existing `codebase.lock` is byte for byte unchanged after a refusal (NB-0046); the constant `XZ_UNSUPPORTED` is renamed after what it now means (the error code CBK-0490 does not change); `docs/fetch.md` names `EXTRACTABLE` and says `tool add` and `setup` refuse those artifacts; `docs/cli.md` says that `tool add` of a tool already pinned and locked with a non-extractable artifact now exits 1 (it used to exit 0).
- The rules of `AGENTS.md`; no new third-party dependency (the JSON parser and semver handling the workspace already has; if ordering versions needs code, it is written once in `codebase-tools` or `codebase-store` and tested there); no `unsafe`. Error codes, if new ones are needed, from the first free `CBK-` number (grep the crates and `docs/*.md`). The CI portability lessons of MIS-0026 to MIS-0030 (gated items, generous time bounds, temp directories only, decoys only there, `cargo fmt --all` before every push).

## Spikes

None.

## Out of scope

The Bun manifest (the next mission, which uses V3). `tar.xz` extraction (NB-0022). PGP verification (NB-0018). LTS-aware choice for Node ("the newest LTS" is a different question from "the newest release"; `docs/tools.md` says that `latest` is the newest release). Anything on Windows beyond keeping the tests portable.

## Context

NB-0045, NB-0046, NB-0022; `docs/cli.md`, `docs/tools.md`, `docs/store.md`, `docs/fetch.md`; `crates/codebase/src/tool_add.rs`, `tool_outdated.rs`, `tool_common.rs`, `setup.rs`; `crates/codebase-tools/src/model.rs` (`Versions`); the git subprocess helper of DEC-0046, `crates/codebase-vcs/src/tags.rs` (`ls-remote`); `registry/tools/node.toml`; MIS-0022 and MIS-0029 (Logs and reviews).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | one rule for `latest`, `json-index` resolved | `cargo nextest run -p codebase --test tool_cli` (and the unit tests of the version rule): `tool add acme-json@latest` against a fixture index (alphas first, a `v` prefix, build metadata) pins the newest stable without `v`; `tool outdated` reports a newer `json-index` release and exit 10, or "up to date" and exit 0; an empty or all-pre-release index is the error of V1 (fails before: CBK-0500 and "not checked") |
| J2 | `git-tags` resolved | the same tests with a local bare repository: tags matched by the template, `^{}` lines ignored, newest stable chosen; `tool outdated` reports it (fails before: CBK-0500 and "not checked") |
| J3 | `setup` refuses before writing, leftovers closed | `cargo nextest run -p codebase --test setup --test tool_cli`: V4 (exit 1, no lock, no request) and the lock-unchanged check of V5 (the V4 test fails before: a lock is written); the docs of V5; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

Ordering versions needs a new dependency; `git ls-remote` cannot be run through `codebase-vcs` (DEC-0046) without changing its public behaviour for its existing callers; the cache of `tool outdated` needs a format change of `state`.

## Log
- 2026-11-30, coder: started on `claude/mis-0031-version-sources` from 23beeac. No spike. The model has no tag template for `git-tags` (`Versions::GitTags { url }`, the parser and the committed `schema/codebase-tool-manifest-1.json`), and adding one changes the schema, outside `touches`: the template is implemented and tested where the contract allows (`codebase_store::newest_release`, `latest_in_tags`), the command passes none, so a `git-tags` tag is taken whole; the manifest key is left to the Bun mission (NB-0048). The git helper of DEC-0046 applies no timeout; none was added. No stop condition met: no new dependency (versions ordered by hand in `codebase-store`), `list_tags` unchanged (a new `list_tag_names`), the cache format unchanged (same two lines, another key).
- 2026-11-30, coder: J1 (18f4966 tests, dca95b4), J2 (4ed1c08 tests, 895a511), J3 (3217777 tests, 340daed). No new error code (CBK-0501, CBK-0502, CBK-0463, CBK-0460, CBK-0457 reused); `XZ_UNSUPPORTED` renamed `NOT_EXTRACTABLE`. Closes the `latest`/`outdated` and `setup` items of NB-0045 and the lock-stability and exit-code items of NB-0046. Report in `work/runs/MIS-0031/report.md`, notebook NB-0048. Status `review`.
- 2026-11-30, reviewer (fresh, light lane, `work/runs/MIS-0031/review.md`, 0c8621f): valid, no blocking finding. fmt, clippy clean; nextest 1120 passed, 9 skipped; CI green on the three systems at 730f5f4. The `latest` rule held against 19 version lists and 11 malformed documents (pre-releases, build-metadata ties, `V`, leading zeros, four parts, 200 000 nesting levels: CBK-0501, no crash); `setup` refused every mixed `tar.xz` contract with no request and both files unchanged (sha256). The tag template of V3 cannot be named by any manifest (no schema key, `schema/` outside the touches): taking a tag whole is what the commands do; judged non-blocking, carried by the Bun mission.
- 2026-11-30, orchestrator: done. The coder's note was numbered NB-0047, which MIS-0030 had already taken on `main`: renumbered NB-0048 in the note, the mission, the report and the review. Review candidates in NB-0049.
