+++
id = "MIS-0018"
title = "The tool manifest: a typed, validated model and the artifact of a platform"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0014"]
decided = ["DEC-0018", "DEC-0019", "DEC-0039"]
touches = ["crates/codebase-tools/", "Cargo.toml", "Cargo.lock", "deny.toml", "schema/", "tests/fixtures/tools/", "tests/expect/tools/", "docs/tools.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A new crate, `codebase-tools`, reads a tool manifest (`design/05` §3, `schema = 1`), checks it, and says which artifact a platform downloads and where the binary is inside it. Pure: no network, no file written, no process. The model is used by the lock (MIS-0019), the fetch (MIS-0020) and the commands (MIS-0022).

## Why

Everything else of INI-0003 stands on one format for "a tool described as data" (DEC-0019). It has to be strict, so that a wrong manifest is refused with a message that names the key, and small, so that it can be reviewed like any other file of a policy repository.

## Constraints

- Input is TOML text. Keys: top level `schema` (must be `1`), `name`, `homepage`, `licence`, `bins`; `[versions]` with `source` (`github-releases`, `json-index`, `git-tags`), and the keys of that source (`repo`, `tag`; `url`, `path`; `url`); one or more `[[artifact]]` with `platforms`, `url`, `archive` (`tar.gz`, `tar.xz`, `zip`, `none`), `bin_path`, and optional `os`, `arch`, `libc` mapping tables; `[verify]` with optional `checksums = { url, format }` (`format = "sha256sum"` only in this mission) and optional `provenance = { kind, … }` whose `kind` is one of `github-attestation`, `sigstore`, `minisign`, `pgp-checksums`; this mission parses and validates `provenance`, it does not verify anything. An unknown key, at any level, is an error.
- `licence` is an SPDX identifier and is checked with the same rule as the rest of the repository (no GPL, AGPL or LGPL tool is accepted: `CBK-0427` names the licence). A missing `licence` is an error.
- Platforms: `darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl`, `windows-x64`, `windows-arm64`, and `linux-x64` and `linux-arm64` meaning "either libc". Any other string is an error. A platform in two `[[artifact]]` tables is an error. A platform nobody lists has no artifact, which is not an error: `artifact(platform)` returns "none for this platform" and the caller says so.
- Templating: `{version}`, `{os}`, `{arch}`, `{libc}`, `{ext}` and nothing else. `{os}`, `{arch}` and `{libc}` are looked up in the artifact's mapping tables, and the platform's own word is used when the table has no entry. An unknown placeholder, an unclosed `{`, or a placeholder whose value cannot be known for the platform (`{libc}` for `windows-x64`) is an error naming the key. No expression, no condition.
- `bin_path` and every `bins` entry: relative, `/` separated, no `..`, no absolute path, no drive letter, not empty. On a `windows-*` platform a `bin_path` without an extension is an error (the `.exe` must be explicit, as in the example of `design/05`).
- `[versions]` and `[verify]` URLs are `https://` only; a `http://` or a `file://` URL is an error (`CBK-0428`). Tests that need a local server do not use manifests: they build the model in code.
- Errors are collected, not first-only: one run reports every problem of a manifest, each with the manifest path, the TOML key path and, for TOML syntax errors, the line. Codes from `CBK-0427`, listed in the Log; DEC-0039 for every message.
- Rust rules of `AGENTS.md` apply. The crate depends on `serde`, `toml` and `schemars` as the other crates do, with versions already pinned in the workspace; a new dependency is a reason to stop unless it is permissive and needed for the checks below.
- The JSON Schema of the manifest is committed as `schema/codebase-tool-manifest-1.json` and kept in step by a test, as `schema/codebase-workspace-1.json` is.

## Spikes

None.

## Out of scope

Real manifests of Node, Bun, gitleaks and the others: their asset names are not checked here (`design/05` §3 calls them unverified), and a manifest is written from the vendor's own release page, in a later mission. Version resolution from the network (`design/05` §4). The lock (MIS-0019). Downloading, verifying, extracting. The aqua importer (TC-09). Delegated toolchains (rustup, uv, Go).

## Context

`design/05` §2, §3, §4; `design/02` §3.6 (`[toolchain.tools]`); `design/11` §6 (Rust rules); DEC-0018, DEC-0019, DEC-0039; `crates/codebase-contract` for how a schema is generated and kept in step.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a manifest is accepted or refused with every problem named | `cargo nextest run -p codebase-tools --test manifest`: `tests/fixtures/tools/valid/*.toml` (at least a GitHub-releases tool with a checksum file and a provenance, a JSON-index tool with `tar.xz`, a single binary with `archive = "none"`) parse and re-serialise to the same model; each file of `tests/fixtures/tools/invalid/*.toml` gives exactly the diagnostics of the same name under `tests/expect/tools/` (unknown key, `schema = 2`, no `licence`, an AGPL licence, a ranged version in `[versions]`, `http://`, `file://`, a path with `..`, a Windows `bin_path` without `.exe`, an unknown placeholder, `{libc}` on Windows, a duplicated platform, an unknown platform, a manifest with three problems that reports all three) |
| J2 | the artifact of each platform is the right one | `cargo nextest run -p codebase-tools --test artifact`: for the three valid manifests and each of the eight platforms (and the two "either libc" ids), `artifact(platform, version)` gives the expected URL, archive kind and `bin_path` in `tests/expect/tools/artifacts.json`; a platform with no `[[artifact]]` gives "none for this platform"; `linux-x64` resolves to a `linux-x64-gnu` or `linux-x64-musl` artifact when one of them is listed and to the `linux-x64` one when it is |
| J3 | the schema is committed and the error codes are listed | `cargo nextest run -p codebase-tools --test schema`: the generated schema equals `schema/codebase-tool-manifest-1.json`, and validates every file of `tests/fixtures/tools/valid/`; every code of the crate appears once in `docs/tools.md`; `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo deny check` are clean |

## Stop when

A check needs a key `design/05` §3 does not give (for example a second archive layer, or a version scheme that is not semver) and the choice is not obvious from the section: record it and ask. A new dependency would be needed.

## Log
- 2026-11-26: built by the coder session on `claude/mis-0018-tool-manifest` (J1 8e5f510 tests, cc03abc code; J2 59ef3f7, c2d7ee6; J3 df4062f, 3d0060b). `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (629 passed, 7 skipped) and `cargo deny check` pass on Linux. Not run: macOS and Windows. No new dependency.
- Error codes of the crate, all in `crates/codebase-tools/src/diagnostic.rs` and described once each in `docs/tools.md`: CBK-0427 licence refused, CBK-0428 URL not https, CBK-0429 TOML syntax, CBK-0430 unknown key, CBK-0431 missing key, CBK-0432 wrong type, CBK-0433 schema missing or not 1, CBK-0434 value not acceptable, CBK-0435 unknown platform, CBK-0436 duplicate platform, CBK-0437 placeholder (unknown, unclosed, not allowed, no value on the platform), CBK-0438 unsafe path, CBK-0439 Windows `bin_path` without extension, CBK-0440 ranged tag.
- Where the contract left room, the coder chose (for the owner to confirm): `homepage` is required and only checked non-empty; `[verify]` is optional; only `github-attestation` has keys in `provenance` (`repo`, optional `signer_workflow`, from `design/05` §3), the three other kinds accept `kind` alone until the mission that verifies them; "a ranged version in `[versions]`" is read as a `tag` that has a range character (`^ ~ * < > = | ,` or a space), and a `tag` must contain `{version}`; artifact URLs are `https://` only like `[versions]` and `[verify]` ones; `{ext}` is the archive extension and has no value when `archive = "none"`; `bin_path` takes the same placeholders as `url`; `linux-x64` asked resolves to `linux-x64`, else `-gnu`, else `-musl`, and a libc platform asked falls back to a `linux-x64` listing; in an SPDX `OR` one acceptable side is enough, in `AND` every side must be (`Apache-2.0 OR GPL-3.0-only` is accepted).
- 2026-11-26, reviewer (`work/runs/MIS-0018/review.md`, light lane): valid, no blocking finding; 629 passed; about 75 hostile inputs in a scratch crate, none got through a rule of the contract; notebook NB-0016 to NB-0018.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option each time, nothing reopened: the coder's choices above stand (the stricter reading each time: https only, `homepage` required, `tag` with `{version}`); the SPDX `OR` rule stays as built and is NB-0017; the keys of the three other provenance kinds are settled by the mission that verifies them (NB-0018).
