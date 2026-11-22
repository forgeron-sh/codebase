# 11. Architecture and codebase of Hallmark itself

Hallmark is built the way Fonderie is built (strict lints, forbid unsafe, thiserror/anyhow split, one crate per concern [I2]), managed with Jig (missions, checks frozen before work [I3]), and its technology choices go through Bench (needs, spikes, verdicts [I4]). This file gives the workspace layout, boundaries, the policies, and the list of Bench needs that replace "we picked crate X".

## 1. Workspace layout

```text
hallmark/
  Cargo.toml                 workspace, lints, [workspace.dependencies]
  rust-toolchain.toml        1.93.0 (as Fonderie and Jig)
  clippy.toml  deny.toml  rustfmt.toml  .config/nextest.toml
  hallmark.toml              Hallmark certifies itself (§11)
  checks.toml                Jig/Assay checks of the missions (§13)
  .jig/                      decisions, initiatives, missions (already present)
  crates/
    hallmark-contract/       schema types, parsing, validation, JSON Schema export, migrations of the schema. No I/O.
    hallmark-model/          workspace model: projects, kinds, edges, selectors, provenance. No I/O (takes a FileSource trait).
    hallmark-ecosystems/     manifest readers: npm, cargo, uv/pep621, go. Pure parsers over bytes.
    hallmark-vcs/            git index, diff, history reads (gix); the FileSource implementation
    hallmark-rules/          rule engine: L1 primitives, CEL host, delegate rules, waivers, fixes, self-test runner
    hallmark-starlark/       L3 host (feature-gated, tier 3)
    hallmark-template/       rendering (MiniJinja wrapper), layer resolution, composition, ownership
    hallmark-update/         three-way update, migrations, answers, lock
    hallmark-tools/          tool manifests, resolution, download, verification, store install, shims
    hallmark-engine/         task graph, keys, scheduler, process supervision, local CAS/AC, resource broker
    hallmark-sandbox/        Linux Landlock helper, observe tracer (Linux), write-diff (all)
    hallmark-remote/         REAPI client (tonic), auth (OIDC, tokens)
    hallmark-report/         findings → text, JSON, SARIF, GitHub annotations; status JSON
    hallmark-mcp/            MCP server over the model and rules
    hallmark-lsp/            language server (tier 2)
    hallmark/                the binary: CLI (clap), config, composition root. Nothing depends on it.
    hallmark-shim/           tiny launcher, std only
    hallmark-cache-server/   `hallmark cache serve` (tier 6), separate binary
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
   └── tools ◄── engine
mcp, lsp ── rules, model, report
hallmark (bin) ── everything; nothing depends on it
```

Enforced the Fonderie way: `deny.toml` `[[bans.deny]]` with `wrappers` [I2] (for example `tonic` only wrapped by `hallmark-remote`, `gix` only by `hallmark-vcs`, `starlark` only by `hallmark-starlark`), plus clippy `disallowed-types` for `std::process::Command` outside `hallmark-engine`, `hallmark-tools` and `hallmark-sandbox`, and `disallowed-methods` for `std::env::var*` outside the binary's config module. Each ban has a failing fixture in `cargo xtask lint-selftest`, as Fonderie does [I2]. And `hallmark check` on Hallmark itself expresses the same rules at project level (§11).

`hallmark-contract` and `hallmark-model` do no I/O, like `jig-model` [I3]: they are the crates Jig and Bench may depend on ([16](16-jig-bench-integration.md) §4).

## 3. Public versus internal APIs

| Surface | Stability |
| --- | --- |
| `hallmark.toml` schema, layer format, tool manifest format, lock format | versioned, documented, migrated (02 §7) |
| CLI flags, exit codes, `--json` schemas, SARIF shape, status JSON | semver of the binary; JSON schemas carry `"schema": "hallmark-<thing>/<n>"` |
| Starlark/CEL API (`api = 1`) | versioned |
| Plugin ABI (WASM, tier 4+) | WIT world `hallmark:ecosystem@1.0.0`, versioned |
| Rust crates `hallmark-contract`, `hallmark-model` | published to crates.io at 0.x; semver; the only library API promised |
| all other crates | `publish = false`, internal |

## 4. Plugin ABI (tier 4+, ecosystems only)

```wit
package hallmark:ecosystem@1.0.0;
interface reader {
  record manifest-file { path: string, bytes: list<u8> }
  record project { path: string, aliases: list<string>, languages: list<string> }
  record edge { from: string, to: string, scope: string, version-req: option<string>, line: option<u32> }
  discover: func(files: list<string>) -> list<string>;              // manifest paths it wants
  read: func(manifests: list<manifest-file>) -> result<tuple<list<project>, list<edge>>, string>;
}
world ecosystem { export reader; }
```

No WASI filesystem or network: the host passes bytes. Fuel-limited. Host choice is Bench need BN-13 (wasmtime 51, Apache-2.0 WITH LLVM-exception, fuel and epoch interruption, component model Tier 1; minimal builds without the compiler shrink `libwasmtime` from 19 MB to about 2 MB but need precompiled modules [X36]; wasmer 7.5 MIT; extism 1.41 BSD-3 [X37]). Binary size is a gate: the default `hallmark` binary must stay under a size budget (proposal: 25 MB stripped), so the WASM host may ship as a separate feature-gated build until plugins are common.

## 5. Async runtime, concurrency, errors, logging

- **tokio** for the engine's process supervision, the REAPI client (tonic requires it) and the cache server; **rayon** for CPU-parallel rule evaluation and hashing; the model/rules crates are synchronous. Fonderie's rules apply: no bare `tokio::spawn` (a spawner with a cancellation token), no lock held across `.await` [I2]. Bench need BN-06 (preliminary ring `adopt` as a hypothesis, since Fonderie already runs tokio 1.54 [I2]).
- **Errors**: `thiserror` in libraries, `anyhow` in the binary, no `Box<dyn Error>` in public APIs [I2]. User-facing errors carry `HMK-` codes (10 §4) in a `Diagnostic` type separate from internal errors; an internal error is exit 3 with "please report" and the redacted bundle path.
- **Logging**: `tracing` with a human renderer and `--log-format json`; `HALLMARK_LOG=debug`; never log env values or file contents at any level.

## 6. Lints and code rules

Copied from Fonderie's workspace (`unsafe_code = "forbid"`, deny `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `let_underscore_must_use`, `allow_attributes`, `wildcard_enum_match_arm`, `dbg_macro`, `todo`, `unimplemented`) [I2] and its AGENTS rules (exhaustive matches, `#[expect]` with reason, no abstraction without two uses). Two Hallmark-specific consequences:

- **`forbid(unsafe_code)` and the sandbox**: Landlock and ptrace need syscalls. Use the `landlock` crate (safe API) and `nix` for ptrace/seccomp; the one place needing `unsafe` (pre-exec hooks, `CommandExt::pre_exec` is unsafe) lives in `hallmark-sandbox`, which carries its own `#![deny(unsafe_code)]` with `#[expect(unsafe_code, reason = ...)]` on the one function, reviewed as T2 in Jig's risk paths. Fonderie's pattern of a crate-local `clippy.toml` for exceptions [I2] applies.
- **Windows**: Job objects need `windows-sys` FFI; same treatment, in `hallmark-engine::platform::windows`.

## 7. Testing strategy

| Layer | Tool | Notes |
| --- | --- | --- |
| unit + property | cargo-nextest, proptest | Fonderie's stack [I2] |
| golden outputs | insta | snapshots regenerated then read, never edited by hand [I2] |
| rule self-tests | `hallmark rules test` | every rule, pass and fail fixtures (03 §9) |
| model differential | xtask corpus | manifest parsers vs `cargo metadata`, `bun pm ls` |
| key golden + fuzz | insta + cargo-fuzz | 06 §15 |
| cache differential | xtask corpus | 06 §15, weekly + before release |
| adversarial | fixtures | malicious archives, escaping symlinks, hostile cache server, injection text in READMEs read by rules (Fonderie rule 19 [I2]) |
| e2e CLI | `assert_cmd` + temp repos | transcripts in 10 are e2e tests |

CI matrix (GitHub Actions): `ubuntu-24.04` (x64), `ubuntu-24.04-arm`, `macos-15` (arm64), `macos-13` (x64, while available; **unverified** runner availability end of 2026), `windows-2025` (x64); musl build check on Alpine container. `check`/`new`/`update` tests run on all; engine and tools tests on all; sandbox tests on Linux only.

## 8. Benchmarks

`cargo xtask bench` with criterion on: model build (Forgeron, a synthetic 2,000-project repo), `check` warm and cold, key computation for 10k inputs, no-op `run` warm. Tracked per commit on main in a JSON file; a > 20 % regression fails the release checklist (not every PR: noisy runners).

## 9. Release engineering, reproducibility, provenance

- **dist** (axodotdev, v0.34.0 on 2026-11-01, actively released [X61]) for building archives, installers and Homebrew formulas, or a hand-written workflow if dist's assumptions fight the shim/second-binary layout (Bench need BN-20).
- Cross-compilation: native runners per OS; `cargo-zigbuild` (v0.24.1 [X61]) for linux-musl and glibc-floor builds.
- **Reproducible builds**: `--remap-path-prefix` (Cargo's `trim-paths` is still unstable [X63]), `SOURCE_DATE_EPOCH`, `--locked`, pinned toolchain; a CI job rebuilds the release and compares digests.
- **Provenance**: GitHub artifact attestations via `actions/attest` (SLSA Build L2, L3 with an isolated reusable workflow [X62]); minisign signatures on archives (key offline, used by the installer, 05 §10); CycloneDX SBOM (research [CycloneDX]) attached to each release.
- Release cadence: minor every 4–6 weeks; patch as needed; the `schema` number changes at most once a year.

## 10. Compatibility policy

- 0.x until the contract schema 1 has been stable for 3 months across ≥ 10 external repos; then 1.0.
- After 1.0: CLI flags and JSON schemas follow semver; contract schema N-1 supported for at least 12 months after N ships; cache `key_schema` may change in any minor (caches are disposable) and the change is announced.
- MSRV for the published crates: the workspace's pinned Rust minus two minors.
- Platforms: Tier 1 (tested, released): darwin-arm64, linux-x64-gnu, linux-x64-musl, linux-arm64-gnu, windows-x64. Tier 2 (built, not fully tested): darwin-x64, linux-arm64-musl, windows-arm64 (DEC-0035).

## 11. Dogfooding: Hallmark certifies itself

```toml
# hallmark/hallmark.toml
schema = 1
extends = ["path:layers/base", "path:layers/rust", "path:layers/jig"]   # its own official layers, from the tree
[ecosystems.cargo]
projects = "members"
exact_versions = "none"
[kinds.library]
paths = ["crates/hallmark-*"]
[kinds.binary]
paths = ["crates/hallmark", "crates/hallmark-shim", "crates/hallmark-cache-server"]
[[deps.rule]]
id = "pure-core"
deny = { from = "cargo:hallmark-contract | cargo:hallmark-model", to = ["cargo:hallmark-vcs", "cargo:hallmark-engine", "cargo:hallmark-tools"] }
[[deps.rule]]
id = "binaries-are-roots"
deny = { from = "kind:*", to = "kind:binary" }
[[rule]]
id = "crate-bans"
delegate = { task = "deny", selftest = "lint-selftest" }
[toolchain]
rust = { from = "rust-toolchain.toml" }
```

The official layers live in this repository (`layers/`), so every change to a layer is tested by Hallmark's own CI against the fixtures and by certifying the repository itself. Hallmark's CI runs `hallmark check` built from the same commit (bootstrap: the previous release checks the build; the built binary then checks the tree).

## 12. Technology choices as Bench needs

Every technology choice in this study is a hypothesis to be settled by Bench: a need (`NED`), candidates (`TEC`, always with a baseline), criteria (gates and measures), a spike run as a Jig mission, then a verdict (a Jig decision of kind `tech`, `scope = "group"`) [I4]. Hallmark's own `tech` decisions then cite the verdict as `evidence = ["bench:DEC-nnnn"]` [I4]. Ids below are drafts (`BN-nn`); Bench assigns real `NED-`/`SPK-` ids when they are filed there. Rings are my **preliminary hypotheses, not verdicts**.

| Draft | Need | Candidates (baseline first) | Gates | Measures | Proposed spike | Hypothesis ring |
| --- | --- | --- | --- | --- | --- | --- |
| BN-01 | L2 expression language for rules | L1 only (baseline), `cel` 0.16, Starlark-only, regorus | permissive licence; no I/O; terminates; error positions | eval time for 1k rules × 100 projects; conformance-suite pass rate; size delta | write Forgeron's 10 hardest rules in each | CEL `trial`, regorus `hold` |
| BN-02 | L3 scripting | none (baseline), `starlark` 0.14, Rhai 1.27, WASM rules | deterministic; step limits; no unsafe needed in our code | time to write 5 real rules; error message quality; binary size | port `architecture_table`, `neutral entry points` | Starlark `assess` |
| BN-03 | template engine | MiniJinja 3.1 (baseline as current pick), Tera 2.4, handlebars 6.4 | strict undefined; deterministic output; no I/O | Copier template compatibility on 10 public Copier templates; render time | render 10 Copier templates unchanged | MiniJinja `trial` |
| BN-04 | three-way text merge | `git merge-file` subprocess (baseline), gix-merge, diffy, imara-diff + own diff3 | git-compatible markers; no GPL | agreement with git on 1k merge cases; speed | replay update merges on a corpus | gix-merge `trial` |
| BN-05 | git access | `git` CLI subprocess (baseline), gix 0.90; git2 excluded (GPL-2.0 with linking exception, banned by Fonderie [I2]) | works on shallow/sparse/worktree repos; Windows | `ls-files`, diff, read-at-revision latency on Forgeron | | gix `trial` |
| BN-06 | async runtime | std threads (baseline), tokio 1.54, smol | tonic support; process groups; Windows Job objects | idle overhead; binary size | | tokio `adopt` (group already uses it) |
| BN-07 | format-preserving edits | regenerate (baseline), `toml_edit`, JSON CST editor (to find) | comments/order preserved | round-trip fidelity on 500 real manifests | | toml_edit `trial`, JSON `assess` |
| BN-08 | provenance verification | sha256 + TOFU (baseline), sigstore-rs 0.15 (pre-1.0 [X26]), shell out to `gh attestation verify`, minisign-verify | offline verification with bundle; permissive | verify time; failure modes | verify 20 real tool releases | sigstore-rs `assess`, minisign `trial` |
| BN-09 | tool manifest source | hand-written own format (baseline), aqua registry import, proto TOML plugins | licence of the data (aqua MIT) | coverage of the 30 tools the group uses; maintenance minutes/month | import 30 tools from aqua | own+import `trial` |
| BN-10 | MCP server SDK | own JSON-RPC (baseline), rmcp 3.11 | licence clarified (GitHub reports NOASSERTION [X69]) | lines of code; spec version support | | rmcp `assess` |
| BN-11 | diagnostics rendering | own (baseline), miette 7.6, annotate-snippets | maintenance (miette last release 2025-04 [X70]) | output quality, Windows terminals | | `assess` both |
| BN-12 | credential storage | env only (baseline), `keyring` | macOS/Windows/Linux secret service | | | `assess` |
| BN-13 | WASM host | no plugins (baseline), wasmtime 51, wasmer 7.5, extism 1.41 | fuel/epoch; component model; licence | binary size delta, instantiate time | an npm reader as a plugin | wasmtime `assess` |
| BN-14 | object storage for the cache server | local disk (baseline), R2, S3, GCS, MinIO via `object_store` | conditional writes; S3 API | cost model (08 §3.2); p95 latency from GitHub runners | | R2 `trial` |
| BN-15 | gRPC stack | tonic 0.14 | rustls; zstd | throughput vs bazel-remote | REAPI client against bazel-remote | tonic `trial` |
| BN-16 | digest function | SHA-256 via `sha2` (baseline), via `aws-lc-rs`/`ring`, BLAKE3 | REAPI interop | GB/s on M-series and x86 CI | hash Forgeron's tree 100× | SHA-256 `adopt` hypothesis |
| BN-17 | globbing / ignore | globset + ignore 0.4 (ripgrep), wax | gitignore semantics identical to git | agreement with `git check-ignore` on corpus | | globset+ignore `adopt` hypothesis |
| BN-18 | file watching | polling (baseline), notify 9 | macOS FSEvents, inotify limits, Windows | missed-event rate under load | | notify `trial` |
| BN-19 | CLI framework | clap 4.6 | completions; help quality | | | clap `adopt` |
| BN-20 | release pipeline | hand-written workflow (baseline), dist 0.34 | attestations; multiple binaries | | | dist `trial` |
| BN-21 | Linux sandbox | none (baseline), `landlock` 0.4.8, bubblewrap | unprivileged on GitHub runners | overhead on Forgeron's tests | | landlock `assess` |
| BN-22 | file-access tracer | write-diff only (baseline), ptrace via `nix`, seccomp-unotify | static binaries covered | overhead; missed accesses on a fixture suite | trace Forgeron's vitest | ptrace `assess` |

Example of one need as Bench would file it:

```markdown
+++
id = "NED-0000"                      # assigned by Bench
title = "An expression language for Hallmark's level-2 rules"
raised_by = "hallmark:DEC-0010"
candidates = ["TEC-cel", "TEC-starlark", "TEC-regorus", "TEC-l1-only"]
criteria = [
  { kind = "gate", text = "licence in Bench's allowed list" },
  { kind = "gate", text = "evaluation cannot loop forever or perform I/O" },
  { kind = "measure", text = "p95 evaluation of 1,000 rules over 100 projects", threshold = "< 50 ms", weight = 3 },
  { kind = "measure", text = "Forgeron's 10 hardest project-level rules expressible", threshold = ">= 9", weight = 5 },
]
+++
Context: Hallmark (design/03 §4). Products: Hallmark; possibly Jig's content rules later.
```

## 13. Hallmark's `checks.toml` (first missions)

In Assay's format, as Jig requires [I3]. Written by mission authors before the work; the tests do not exist yet, so every mission stays `draft` until its protected tests land on main.

```toml
[check.contract-parse]
run = "cargo nextest run -p hallmark-contract --test parse"
inputs = ["Cargo.toml", "Cargo.lock", "crates/hallmark-contract/**"]
protected = ["crates/hallmark-contract/tests/parse.rs", "crates/hallmark-contract/tests/fixtures/**"]
network = "none"
timeout = "5m"

[check.contract-schema-export]
run = "cargo nextest run -p hallmark-contract --test json_schema"
inputs = ["Cargo.toml", "Cargo.lock", "crates/hallmark-contract/**", "schema/**"]
protected = ["crates/hallmark-contract/tests/json_schema.rs", "schema/hallmark-1.json"]
network = "none"
timeout = "5m"

[check.model-npm-cargo]
run = "cargo nextest run -p hallmark-ecosystems --test model"
inputs = ["Cargo.toml", "Cargo.lock", "crates/hallmark-model/**", "crates/hallmark-ecosystems/**", "tests/fixtures/**"]
protected = ["crates/hallmark-ecosystems/tests/model.rs", "tests/fixtures/model/**"]
network = "none"
timeout = "10m"

[check.rules-selftest]
run = "cargo run -p hallmark -- rules test layers/"
inputs = ["Cargo.toml", "Cargo.lock", "crates/**", "layers/**"]
network = "none"
timeout = "10m"

[check.forgeron-parity]
run = "cargo nextest run -p hallmark --test forgeron_parity"
inputs = ["Cargo.toml", "Cargo.lock", "crates/**", "layers/**", "tests/corpus/forgeron.lock"]
protected = ["crates/hallmark/tests/forgeron_parity.rs", "tests/expect/forgeron/**"]
network = "none"
timeout = "15m"

[check.dogfood]
run = "cargo run -p hallmark -- check"
inputs = ["Cargo.toml", "Cargo.lock", "crates/**", "layers/**", "hallmark.toml"]
network = "none"
timeout = "5m"

[check.crate-bans]
run = "cargo xtask lint-selftest"
inputs = ["Cargo.toml", "Cargo.lock", "deny.toml", "clippy.toml", "xtask/**"]
network = "none"
timeout = "15m"

[check.parity-hidden]
run = "jig-holdout hallmark-forgeron-parity-hidden"
holdout = true
```

`forgeron-parity` compares `hallmark check` on a pinned copy of Forgeron with the expected findings (the output of its own scripts on the same commit). Its holdout twin uses a different Forgeron commit with injected violations the implementer never sees.

## 14. Decisions of this file

1. **Fonderie's workspace style, crate-level boundaries enforced by deny.toml wrappers and clippy bans, each with a failing fixture.**
2. **`hallmark-contract` and `hallmark-model` are pure and the only published library crates** (DEC-0038).
3. **tokio for processes and gRPC, rayon for CPU work** (pending BN-06).
4. **The one unsafe island is the sandbox pre-exec hook, reviewed as T2.**
5. **Official layers live in Hallmark's repo and certify Hallmark itself.**
6. **Every technology pick is a Bench need with a hypothesis ring; no `tech` decision is accepted without a verdict or an explicit "small utility" exemption** (Bench's DEC-0006 option a: products are not blocked on Bench [I4]).
7. **Releases: attestations, minisign, SBOM, reproducible rebuild check** (DEC-0042).
