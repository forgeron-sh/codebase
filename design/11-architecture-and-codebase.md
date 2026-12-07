# 11. Architecture and codebase of Codebase itself

Codebase is built the way Fonderie is built (strict lints, forbid unsafe, thiserror/anyhow split, one crate per concern [I2]), managed with a light internal process (decisions, missions, acceptance checks frozen before the work: `work/README.md`), and its technology choices are settled by short spikes (technology checks, §12). This file gives the workspace layout, boundaries, the policies, and the list of technology checks that replace "we picked crate X".

## 1. Workspace layout

```text
codebase/
  Cargo.toml                 workspace, lints, [workspace.dependencies]
  rust-toolchain.toml        1.93.0 (as Fonderie)
  clippy.toml  deny.toml  rustfmt.toml  .config/nextest.toml
  codebase.toml              Codebase certifies itself (§11)
  work/                      decisions, initiatives, missions, process (already present)
  crates/
    codebase-contract/       schema types, parsing, validation, JSON Schema export, migrations of the schema. No I/O.
    codebase-model/          workspace model: projects, kinds, edges, selectors, provenance. No I/O (takes a FileSource trait).
    codebase-ecosystems/     manifest readers: npm, cargo, uv/pep621, go. Pure parsers over bytes.
    codebase-vcs/            git index, diff, history reads (gix); the FileSource implementation
    codebase-rules/          rule engine: L1 primitives, CEL host, delegate rules, waivers, fixes, self-test runner
    codebase-starlark/       L3 host (feature-gated, tier 3)
    codebase-template/       rendering (MiniJinja wrapper), layer resolution, composition, ownership
    codebase-update/         three-way update, migrations, answers, lock
    codebase-tools/          tool manifests, resolution, download, verification, store install, shims
    codebase-engine/         task graph, keys, scheduler, process supervision, local CAS/AC, resource broker
    codebase-sandbox/        Linux Landlock helper, observe tracer (Linux), write-diff (all)
    codebase-remote/         REAPI client (tonic): built (MIS-0069, synchronous API, hand-written clients, fails soft), used by `codebase` alone (MIS-0070: `run/remote.rs`, the second level behind the store of `codebase-cache`); auth (OIDC, tokens) later
    codebase-report/         findings → text, JSON, SARIF, GitHub annotations; status JSON; a workflow run as checks (steps)
    codebase-status/         the status report of one repository, codebase-status/1: model, JSON, JSON Schema, text (pure)
    codebase-diagnostic/     the diagnostic of an engine, codebase-diagnostic/1, and the parsers of tool output (SARIF, cargo JSON, regex, json-path, unified diff): pure, bytes in, diagnostics out (MIS-0092)
    codebase-mcp/            MCP server over the model and rules
    codebase-lsp/            language server (tier 2)
    codebase/                the binary: CLI (clap), config, composition root. Nothing depends on it.
    codebase-shim/           tiny launcher, std only
    codebase-cache-server/   `codebase cache serve` (tier 6), separate binary
  xtask/                     cargo xtask check | lint-selftest | corpus | release
  tests/
    corpus/                  differential repos (pinned commits, fetched by xtask, not vendored)
    fixtures/                small repos for golden tests
  docs/                      user docs (10 §10), generated reference
```

## 2. Dependency rules between crates

```text
contract ◄── model ◄── ecosystems
   ▲          ▲  ▲
   │          │  └── vcs
   │          ├── rules ◄── starlark
   │          ├── template ◄── update
   │          ├── engine ◄── sandbox, remote
   │          └── report
   └── tools ◄── engine, fetch
              fetch, tools ◄── store (the tool store, $CODEBASE_HOME/tools: install, lock, locate)
mcp, lsp ── rules, model, report
plan ── rules, model (and contract through it); used by the binary only (the task plan, MIS-0025)
cache ── nothing of the workspace, `sha2` and `prost` (the REAPI messages, reached from this crate alone); used by the binary only (the task key, schema 1, its canonical encoding and the cache record as an `ActionResult`: pure, no file, no process, no clock: MIS-0054; and, in its module `store` only, the local store `$CODEBASE_HOME/cache` of records and blobs, written atomically and read verified, with `std` file locking: MIS-0055)
run ── nothing of the workspace; used by the binary only (the scheduler of `codebase run`, a state machine over an executor: no process, no clock, MIS-0026)
broker ── nothing of the workspace, std only; used by the binary only (the machine-wide slots of task classes, files of $CODEBASE_HOME/locks/slots under advisory locks: no daemon, no process, MIS-0027)
observe ── model (its one glob matcher); used by the binary only (observe mode of `codebase run`: snapshots of the listed paths, metadata only, and the writes outside a task's outputs; no process, no git, no thread, MIS-0042)
junit ── nothing of the workspace; used by the binary only (JUnit XML reports into test outcomes, bytes in, outcomes out, `roxmltree`: MIS-0041)
diagnostic ── contract, model (`Finding`), `regex`; used by the binary and later by the engine runner only; `contract` and `model` must not depend on it (`pure-core`): bytes in, diagnostics out, no file, no process, no clock (MIS-0092)
github ── nothing of the workspace; used by the binary only (the GitHub Checks API client of `codebase check --annotate github`, the one crate that sends a token, `ureq` as fetch does: MIS-0040)
codebase (bin) ── everything; nothing depends on it
```

Enforced the Fonderie way: `deny.toml` `[[bans.deny]]` with `wrappers` [I2] (for example `tonic` only wrapped by `codebase-remote`, `gix` only by `codebase-vcs`, `starlark` only by `codebase-starlark`), plus clippy `disallowed-types` for `std::process::Command` outside `codebase-engine`, `codebase-tools` and `codebase-sandbox`, and `disallowed-methods` for `std::env::var*` outside the binary's config module. Each ban has a failing fixture in `cargo xtask lint-selftest`, as Fonderie does [I2]. And `codebase check` on Codebase itself expresses the same rules at project level (§11).

`codebase-contract` and `codebase-model` do no I/O: they are the crates other tools of the group could depend on later (DEC-0038 is withdrawn, so publishing them is decided when someone needs it).

## 3. Public versus internal APIs

| Surface | Stability |
| --- | --- |
| `codebase.toml` schema, layer format, tool manifest format, lock format | versioned, documented, migrated (02 §7) |
| CLI flags, exit codes, `--json` schemas, SARIF shape, status JSON | semver of the binary; JSON schemas carry `"schema": "codebase-<thing>/<n>"` |
| Starlark/CEL API (`api = 1`) | versioned |
| Plugin ABI (WASM, tier 4+) | WIT world `codebase:ecosystem@1.0.0`, versioned |
| Rust crates `codebase-contract`, `codebase-model` | published to crates.io at 0.x; semver; the only library API promised |
| all other crates | `publish = false`, internal |

## 4. Plugin ABI (tier 4+, ecosystems only)

```wit
package codebase:ecosystem@1.0.0;
interface reader {
  record manifest-file { path: string, bytes: list<u8> }
  record project { path: string, aliases: list<string>, languages: list<string> }
  record edge { from: string, to: string, scope: string, version-req: option<string>, line: option<u32> }
  discover: func(files: list<string>) -> list<string>;              // manifest paths it wants
  read: func(manifests: list<manifest-file>) -> result<tuple<list<project>, list<edge>>, string>;
}
world ecosystem { export reader; }
```

No WASI filesystem or network: the host passes bytes. Fuel-limited. Host choice is technology check TC-13 (wasmtime 51, Apache-2.0 WITH LLVM-exception, fuel and epoch interruption, component model Tier 1; minimal builds without the compiler shrink `libwasmtime` from 19 MB to about 2 MB but need precompiled modules [X36]; wasmer 7.5 MIT; extism 1.41 BSD-3 [X37]). Binary size is a gate: the default `codebase` binary must stay under a size budget (proposal: 25 MB stripped), so the WASM host may ship as a separate feature-gated build until plugins are common.

## 5. Async runtime, concurrency, errors, logging

- **tokio** for the engine's process supervision, the REAPI client (tonic requires it) and the cache server; **rayon** for CPU-parallel rule evaluation and hashing; the model/rules crates are synchronous. Fonderie's rules apply: no bare `tokio::spawn` (a spawner with a cancellation token), no lock held across `.await` [I2]. technology check TC-06 (preliminary ring `adopt` as a hypothesis, since Fonderie already runs tokio 1.54 [I2]).
- **Errors**: `thiserror` in libraries, `anyhow` in the binary, no `Box<dyn Error>` in public APIs [I2]. User-facing errors carry `CBK-` codes (10 §4) in a `Diagnostic` type separate from internal errors; an internal error is exit 3 with "please report" and the redacted bundle path.
- **Logging**: `tracing` with a human renderer and `--log-format json`; `CODEBASE_LOG=debug`; never log env values or file contents at any level.

## 6. Lints and code rules

Copied from Fonderie's workspace (`unsafe_code = "forbid"`, deny `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `let_underscore_must_use`, `allow_attributes`, `wildcard_enum_match_arm`, `dbg_macro`, `todo`, `unimplemented`) [I2] and its AGENTS rules (exhaustive matches, `#[expect]` with reason, no abstraction without two uses). Two Codebase-specific consequences:

- **`forbid(unsafe_code)` and the sandbox**: Landlock and ptrace need syscalls. Use the `landlock` crate (safe API) and `nix` for ptrace/seccomp; the one place needing `unsafe` (pre-exec hooks, `CommandExt::pre_exec` is unsafe) lives in `codebase-sandbox`, which carries its own `#![deny(unsafe_code)]` with `#[expect(unsafe_code, reason = ...)]` on the one function, reviewed as a T2 change (`work/README.md`). Fonderie's pattern of a crate-local `clippy.toml` for exceptions [I2] applies.
- **Windows**: Job objects need `windows-sys` FFI; same treatment, in `codebase-engine::platform::windows`.

## 7. Testing strategy

| Layer | Tool | Notes |
| --- | --- | --- |
| unit + property | cargo-nextest, proptest | Fonderie's stack [I2] |
| golden outputs | insta | snapshots regenerated then read, never edited by hand [I2] |
| rule self-tests | `codebase rules test` | every rule, pass and fail fixtures (03 §9) |
| model differential | xtask corpus | manifest parsers vs `cargo metadata`, `bun pm ls` |
| key golden + fuzz | insta + cargo-fuzz | 06 §15 |
| cache differential | xtask corpus | 06 §15, weekly + before release; built by MIS-0057 (`docs/corpus.md`, `.github/workflows/corpus.yml`) with the superset check of `--affected` |
| adversarial | fixtures | malicious archives, escaping symlinks, hostile cache server, injection text in READMEs read by rules (Fonderie rule 19 [I2]) |
| e2e CLI | `assert_cmd` + temp repos | transcripts in 10 are e2e tests |

CI matrix (GitHub Actions on Blacksmith runners, `blacksmith-4vcpu-ubuntu-2404`, `blacksmith-6vcpu-macos-15`, `blacksmith-4vcpu-windows-2025`; the older list follows as the target coverage): `ubuntu-24.04` (x64), `ubuntu-24.04-arm`, `macos-15` (arm64), `macos-13` (x64, while available; **unverified** runner availability end of 2026), `windows-2025` (x64); musl build check on Alpine container. `check`/`new`/`update` tests run on all; engine and tools tests on all; sandbox tests on Linux only.

## 8. Benchmarks

`cargo xtask bench` with criterion on: model build (Forgeron, a synthetic 2,000-project repo), `check` warm and cold, key computation for 10k inputs, no-op `run` warm. Tracked per commit on main in a JSON file; a > 20 % regression fails the release checklist (not every PR: noisy runners).

## 9. Release engineering, reproducibility, provenance

- **dist** (axodotdev, v0.34.0 on 2026-11-01, actively released [X61]) for building archives, installers and Homebrew formulas, or a hand-written workflow if dist's assumptions fight the shim/second-binary layout (technology check TC-20).
- Cross-compilation: native runners per OS; `cargo-zigbuild` (v0.24.1 [X61]) for linux-musl and glibc-floor builds.
- **Reproducible builds**: `--remap-path-prefix` (Cargo's `trim-paths` is still unstable [X63]), `SOURCE_DATE_EPOCH`, `--locked`, pinned toolchain; a CI job rebuilds the release and compares digests.
- **Provenance**: GitHub artifact attestations via `actions/attest` (SLSA Build L2, L3 with an isolated reusable workflow [X62]); minisign signatures on archives (key offline, used by the installer, 05 §10); CycloneDX SBOM (research [CycloneDX]) attached to each release.
- Release cadence: minor every 4–6 weeks; patch as needed; the `schema` number changes at most once a year.

## 10. Compatibility policy

- 0.x until the contract schema 1 has been stable for 3 months across ≥ 10 external repos; then 1.0.
- After 1.0: CLI flags and JSON schemas follow semver; contract schema N-1 supported for at least 12 months after N ships; cache `key_schema` may change in any minor (caches are disposable) and the change is announced.
- MSRV for the published crates: the workspace's pinned Rust minus two minors.
- Platforms (superseded by DEC-0093 on 2026-12-07: Linux x64 glibc is the only platform tested and supported for now): Tier 1 (tested, released): darwin-arm64, linux-x64-gnu, linux-x64-musl, linux-arm64-gnu, windows-x64. Tier 2 (built, not fully tested): darwin-x64, linux-arm64-musl, windows-arm64 (DEC-0035).

## 11. Dogfooding: Codebase certifies itself

```toml
# codebase/codebase.toml
schema = 1
extends = ["path:layers/base", "path:layers/rust"]   # its own official layers, from the tree
[ecosystems.cargo]
projects = "members"
exact_versions = "none"
[kinds.library]
paths = ["crates/codebase-*"]
[kinds.binary]
paths = ["crates/codebase", "crates/codebase-shim", "crates/codebase-cache-server"]
[[deps.rule]]
id = "pure-core"
deny = { from = "cargo:codebase-contract | cargo:codebase-model", to = ["cargo:codebase-vcs", "cargo:codebase-engine", "cargo:codebase-tools"] }
[[deps.rule]]
id = "binaries-are-roots"
deny = { from = "kind:*", to = "kind:binary" }
[[rule]]
id = "crate-bans"
delegate = { task = "deny", selftest = "lint-selftest" }
[toolchain]
rust = { from = "rust-toolchain.toml" }
```

The official layers live in this repository (`layers/`), so every change to a layer is tested by Codebase's own CI against the fixtures and by certifying the repository itself. Codebase's CI runs `codebase check` built from the same commit (bootstrap: the previous release checks the build; the built binary then checks the tree).

## 12. Technology checks (spikes)

Every technology choice in this study is a hypothesis to be settled by a short spike: candidates (always with a baseline), gates (pass or fail), measures, then a decision of kind `tech` recording the result and the exact pinned version. The mission that first needs a technology runs its spike first (`work/README.md`, "Technology checks"). Ids are `TC-nn`. The starting hypotheses are mine, **not verdicts**: `adopt` = use without a spike, `trial` = spike at the start of the first mission that uses it, `assess` = spike before deciding and the choice may fail, `hold` = avoid.

| Id | Need | Candidates (baseline first) | Gates | Measures | Proposed spike | Starting hypothesis |
| --- | --- | --- | --- | --- | --- | --- |
| TC-01 | L2 expression language for rules | L1 only (baseline), `cel` 0.16, Starlark-only, regorus | permissive licence; no I/O; terminates; error positions | eval time for 1k rules × 100 projects; conformance-suite pass rate; size delta | write Forgeron's 10 hardest rules in each | CEL `trial`, regorus `hold` |
| TC-02 | L3 scripting | none (baseline), `starlark` 0.14, Rhai 1.27, WASM rules | deterministic; step limits; no unsafe needed in our code | time to write 5 real rules; error message quality; binary size | port `architecture_table`, `neutral entry points` | Starlark `assess` |
| TC-03 | template engine | MiniJinja 3.1 (baseline as current pick), Tera 2.4, handlebars 6.4 | strict undefined; deterministic output; no I/O | Copier template compatibility on 10 public Copier templates; render time | render 10 Copier templates unchanged | MiniJinja `trial` |
| TC-04 | three-way text merge | `git merge-file` subprocess (baseline), gix-merge, diffy, imara-diff + own diff3 | git-compatible markers; no GPL | agreement with git on 1k merge cases; speed | replay update merges on a corpus | gix-merge `trial` |
| TC-05 | git access | `git` CLI subprocess (baseline), gix 0.90; git2 excluded (GPL-2.0 with linking exception, banned by Fonderie [I2]) | works on shallow/sparse/worktree repos; Windows | `ls-files`, diff, read-at-revision latency on Forgeron | | gix `trial` |
| TC-06 | async runtime | std threads (baseline), tokio 1.54, smol | tonic support; process groups; Windows Job objects | idle overhead; binary size | | tokio `adopt` (group already uses it) |
| TC-07 | format-preserving edits | regenerate (baseline), `toml_edit`, JSON CST editor (to find) | comments/order preserved | round-trip fidelity on 500 real manifests | | toml_edit `trial`, JSON `assess` |
| TC-08 | provenance verification | sha256 + TOFU (baseline), sigstore-rs 0.15 (pre-1.0 [X26]), shell out to `gh attestation verify`, minisign-verify | offline verification with bundle; permissive | verify time; failure modes | verify 20 real tool releases | sigstore-rs `assess`, minisign `trial` |
| TC-09 | tool manifest source | hand-written own format (baseline), aqua registry import, proto TOML plugins | licence of the data (aqua MIT) | coverage of the 30 tools the group uses; maintenance minutes/month | import 30 tools from aqua | own+import `trial` |
| TC-10 | MCP server SDK | own JSON-RPC (baseline), rmcp 3.11 | licence clarified (GitHub reports NOASSERTION [X69]) | lines of code; spec version support | | rmcp `assess` |
| TC-11 | diagnostics rendering | own (baseline), miette 7.6, annotate-snippets | maintenance (miette last release 2025-04 [X70]) | output quality, Windows terminals | | `assess` both |
| TC-12 | credential storage | env only (baseline), `keyring` | macOS/Windows/Linux secret service | | | `assess` |
| TC-13 | WASM host | no plugins (baseline), wasmtime 51, wasmer 7.5, extism 1.41 | fuel/epoch; component model; licence | binary size delta, instantiate time | an npm reader as a plugin | wasmtime `assess` |
| TC-14 | object storage for the cache server | local disk (baseline), R2, S3, GCS, MinIO via `object_store` | conditional writes; S3 API | cost model (08 §3.2); p95 latency from GitHub runners | | R2 `trial` |
| TC-15 | gRPC stack | tonic 0.14 | rustls; zstd | throughput vs bazel-remote | REAPI client against bazel-remote | tonic `trial` |
| TC-16 | digest function | SHA-256 via `sha2` (baseline), via `aws-lc-rs`/`ring`, BLAKE3 | REAPI interop | GB/s on M-series and x86 CI | hash Forgeron's tree 100× | SHA-256 `adopt` hypothesis |
| TC-17 | globbing / ignore | globset + ignore 0.4 (ripgrep), wax | gitignore semantics identical to git | agreement with `git check-ignore` on corpus | | globset+ignore `adopt` hypothesis |
| TC-18 | file watching | polling (baseline), notify 9 | macOS FSEvents, inotify limits, Windows | missed-event rate under load | | notify `trial` |
| TC-19 | CLI framework | clap 4.6 | completions; help quality | | | clap `adopt` |
| TC-20 | release pipeline | hand-written workflow (baseline), dist 0.34 | attestations; multiple binaries | | | dist `trial` |
| TC-21 | Linux sandbox | none (baseline), `landlock` 0.4.8, bubblewrap | unprivileged on GitHub runners | overhead on Forgeron's tests | | landlock `assess` |
| TC-22 | file-access tracer | write-diff only (baseline), ptrace via `nix`, seccomp-unotify | static binaries covered | overhead; missed accesses on a fixture suite | trace Forgeron's vitest | ptrace `assess` |

Spikes already assigned to missions: TC-01 (MIS-0005), TC-03 (MIS-0006), TC-05 (MIS-0002), TC-07 (MIS-0006). The others wait for their initiative.

## 13. Acceptance checks of the first missions

Each mission file in `work/missions/` carries its acceptance checks (commands with exact expected results). They are written first, as failing tests, committed separately, and then frozen for the duration of the mission (`work/README.md`). The oracle checks are:

| Check | What it proves | Mission |
| --- | --- | --- |
| contract parse and JSON Schema export | the contract of `design/02` parses, errors are precise, the schema is in sync | MIS-0001 |
| model on npm and Cargo fixtures, differential vs `cargo metadata` | the model reads manifests correctly | MIS-0002 |
| rules self-test, exact findings | every rule has pass and fail fixtures; findings equal the expected files exactly | MIS-0003, MIS-0004 |
| shop example: generated, twelve injected violations, Rust-only variant, first ten minutes | the whole loop works on a repository we control | MIS-0008 |
| golden renders, `new` then `check` on three operating systems | rendering is deterministic and `new` output is conformant | MIS-0006 |
| dogfood: `codebase check` on this repository | Codebase certifies itself with its own layers | MIS-0007 |
| crate bans selftest | each dependency boundary has a failing fixture | MIS-0000 |

The shop example (`examples/shop/`) is generated by Codebase and committed; violation patches under `tests/fixtures/shop-violations/` are applied to temporary copies and compared with `tests/expect/shop/*.json`.

## 14. Decisions of this file

1. **Fonderie's workspace style, crate-level boundaries enforced by deny.toml wrappers and clippy bans, each with a failing fixture.**
2. **`codebase-contract` and `codebase-model` are pure and the only published library crates** (DEC-0038 withdrawn).
3. **tokio for processes and gRPC, rayon for CPU work** (pending TC-06).
4. **The one unsafe island is the sandbox pre-exec hook, reviewed as T2.**
5. **Official layers live in Codebase's repo and certify Codebase itself.**
6. **Every technology pick is a technology check with a starting hypothesis; no `tech` decision is accepted without a passing spike or an explicit "small utility" exemption by the owner.**
7. **Releases: attestations, minisign, SBOM, reproducible rebuild check** (DEC-0042).
