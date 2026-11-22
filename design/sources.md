# Sources

Accessed 2026-11-22 unless stated. Primary unless marked **(secondary)**. **Unverified** claims are listed at the end. Codes `T*`, `N*`, `M*`, `PR1`, `B*`, `RA1`, `BR1`, `BB1`, `P1`, `R1`, `E1`, `LL1`, `SS1`, `GH1`, `GH2`, `CP1`, `CR1`, `RL1`, `OS1`, `RN1`, `RP1`, `SL1` are inherited from `research/hallmark-landscape.md` §12 with the same URLs and are not repeated here, except where this study corrects them (see "Contradictions").

## Internal sources (read-only)

- [I1] Forgeron repository, `/Users/elydelva/Developer/Profesional/Forgeron`: `AGENTS.md`, `.prototools`, `package.json`, `.moon/workspace.yml`, `.moon/toolchains.yml`, `.moon/tasks/all.yml`, `crates/moon.yml`, `templates/crm/moon.yml`, `.dependency-cruiser.cjs`, `scripts/{licenses,check-neutral,deps-selftest,check-templates}.ts`, `scripts/{pre-push,with-check-lock}.sh`, `lefthook.yml`, `commitlint.config.js`, `release-please-config.json`, `rust-toolchain.toml`, `Cargo.toml`, `.github/workflows/ci.yml`, `.github/actions/setup/action.yml`, `.gitignore`, `docs/ARCHITECTURE.md` (Dependency rules, Tooling, Open decisions), `docs/DECISIONS.md` (format, D-085), `docs/reframing.md` §0.
- [I2] Fonderie repository, `/Users/elydelva/Developer/Profesional/fonderie`: `AGENTS.md`, `Cargo.toml`, `clippy.toml`, `deny.toml`, `rust-toolchain.toml`, `xtask/src/{main,check,selftest}.rs`, `missions/M-0001-workspace/mission.toml`, `docs/rust-stack.md` §3–4, `docs/tool-specs.md` §4 (Assay), `crates/fonderie-assay/{Cargo.toml,src/lib.rs,src/key.rs}`.
- [I3] Jig repository, `/Users/elydelva/Developer/Profesional/jig`: `README.md`, `AGENTS.md`, `checks.toml`, `docs/model.md`, `docs/lifecycle.md` (Storage, Enforcement), `docs/cli.md`, `.jig/config.toml`, `.jig/decisions/DEC-0015, 0021, 0022, 0023, 0024, 0025`, `.jig/initiatives/INI-0001`.
- [I4] Bench repository, `/Users/elydelva/Developer/Profesional/bench`: `README.md`, `docs/model.md`, `docs/spike.md`, `docs/stack.md`, `.jig/config.toml`, `.jig/decisions/DEC-0006`, `.jig/missions/MIS-0003/mission.toml`.
- [I5] Hallmark repository, `/Users/elydelva/Developer/Profesional/hallmark`: `AGENTS.md`, `README.md`, `checks.toml`, `.jig/config.toml`, `.jig/vision.md`, `.jig/decisions/DEC-0001…0004`, `.jig/initiatives/INI-0001`, `research/hallmark-landscape.md`.

## Naming and registries

- [X1] npm registry, `hallmark`: https://registry.npmjs.org/hallmark ; downloads: https://api.npmjs.org/downloads/point/last-week/hallmark
- [X2] crates.io API, `hallmark` and `bloomery`: https://crates.io/api/v1/crates/hallmark , https://crates.io/api/v1/crates/bloomery
- [X3] PyPI, `hallmark`: https://pypi.org/pypi/hallmark/json
- [X4] GitHub repository search (Nutlope/hallmark and others): https://api.github.com/search/repositories?q=hallmark+in:name ; GitHub user `hallmark`: https://api.github.com/users/hallmark
- [X5] **(secondary)** HALLMARK+ serial 98691104, via aggregator summaries of https://trademarks.justia.com/986/91/hallmark-98691104.html (page returned 403); HALLMARK CARD STUDIO https://trademark.justia.com/759/38/hallmark-card-75938606.html ; owner listing https://trademarks.justia.com/owners/hallmark-licensing-llc-2333866
- [X6] GitHub org `bloomery-sh`: https://api.github.com/orgs/bloomery-sh ; npm `bloomery`: https://registry.npmjs.org/bloomery ; name candidates via crates.io API and npm registry (`touchmark`, `swage`, `proofmark`, `assaymark`, `hallmark-cli`); DNS observations with `dig +short` for hallmark.dev, hallmark.sh, hallmark.tools, gethallmark.dev, bloomery.sh

## Toolchains

- [X7] proto non-WASM plugins (TOML/JSON/YAML, formats v1/v2): https://moonrepo.dev/docs/proto/non-wasm-plugin
- [X8] proto releases (v0.64.0, 2026-11-14): https://github.com/moonrepo/proto/releases ; hard-link shims detail **(secondary)** newreleases.io summary
- [X9] aqua registry config: https://aquaproj.github.io/docs/reference/registry-config/ ; security: https://aquaproj.github.io/docs/reference/security/ ; registry licence: https://github.com/aquaproj/aqua-registry
- [X10] mise backends: https://mise.jdx.dev/dev-tools/backends/ ; packslip: https://mise.jdx.dev/dev-tools/backends/packslip.html
- [X11] mise.lock: https://mise.jdx.dev/dev-tools/mise-lock.html
- [X12] Corepack not bundled from Node 25: https://github.com/nodejs/corepack ; TSC vote **(secondary)** https://socket.dev/blog/node-js-tsc-votes-to-stop-distributing-corepack
- [X13] Node release lines: https://nodejs.org/en/about/previous-releases
- [X14] Verifying Node binaries: https://github.com/nodejs/node#verifying-binaries
- [X15] Bun installation and platforms: https://bun.com/docs/installation ; releases: https://github.com/oven-sh/bun/releases/latest
- [X16] Bun lockfile: https://bun.com/docs/pm/lockfile
- [X17] python-build-standalone: https://github.com/astral-sh/python-build-standalone
- [X18] uv Python versions: https://docs.astral.sh/uv/concepts/python-versions/ ; uv project layout and lockfile: https://docs.astral.sh/uv/concepts/projects/layout/
- [X19] PEP 751: https://peps.python.org/pep-0751/
- [X20] Go toolchains: https://go.dev/doc/toolchain
- [X21] rustup overrides: https://rust-lang.github.io/rustup/overrides.html
- [X22] rustup security: https://rust-lang.github.io/rustup/security.html
- [X23] foojay Disco API: https://github.com/foojayio/discoapi ; SDKMAN JDKs: https://sdkman.io/jdks
- [X24] `gh attestation verify`: https://cli.github.com/manual/gh_attestation_verify
- [X25] SLSA provenance: https://slsa.dev/spec/v1.0/provenance
- [X26] sigstore-rs: https://github.com/sigstore/sigstore-rs ; https://crates.io/api/v1/crates/sigstore
- [X27] minisign: https://jedisct1.github.io/minisign/ ; minisign-verify: https://crates.io/api/v1/crates/minisign-verify
- [X28] mise shims: https://mise.jdx.dev/dev-tools/shims.html
- [X29] **(secondary)** proto v0.26 native shims: https://moonrepo.dev/blog/proto-v0.26 ; v0.23: https://moonrepo.dev/blog/proto-v0.23
- [X30] Volta (unmaintained, recommends mise): https://github.com/volta-cli/volta

## Rule, script and template engines

- [X31] cel-rust: https://github.com/cel-rust/cel-rust ; https://crates.io/api/v1/crates/cel (0.16.0, 2026-11-14)
- [X32] cel-spec: https://github.com/cel-expr/cel-spec
- [X33] starlark-rust: https://github.com/facebook/starlark-rust ; https://crates.io/api/v1/crates/starlark (0.14.3, 2026-11-21)
- [X34] regorus: https://github.com/microsoft/regorus
- [X35] crates.io API for rhai (1.27.0), mlua (0.12.2), boa_engine (0.22.0), rquickjs (0.14.0), and their READMEs
- [X36] wasmtime Config (fuel, epoch): https://docs.rs/wasmtime/51.0.0/wasmtime/struct.Config.html ; stability tiers: https://docs.wasmtime.dev/stability-tiers.html ; minimal builds: https://docs.wasmtime.dev/examples-minimal.html ; WASI: https://github.com/WebAssembly/WASI ; wasmer crate 7.5.0
- [X37] extism: https://github.com/extism/extism
- [X38] minijinja: https://github.com/mitsuhiko/minijinja (3.1.0) ; tera 2.4.0 and handlebars 6.4.4 via crates.io API
- [X39] tree-sitter crate 0.27.2 (crates.io API); ast-grep licence: https://github.com/ast-grep/ast-grep

## Sandbox and tracing

- [X40] Landlock ABIs 1–12: https://docs.kernel.org/userspace-api/landlock.html ; `landlock` crate 0.4.8 (crates.io API)
- [X41] macOS `sandbox-exec(1)` man page (local, title marked DEPRECATED); Endpoint Security entitlement `com.apple.developer.endpoint-security.client` **(secondary)**, Apple pages did not render
- [X42] fanotify_init(2): https://man7.org/linux/man-pages/man2/fanotify_init.2.html
- [X43] BuildXL sandboxing: https://github.com/microsoft/BuildXL/blob/main/Documentation/Specs/Sandboxing.md
- [X44] bubblewrap: https://github.com/containers/bubblewrap ; **(secondary)** Ubuntu userns restriction: https://discourse.ubuntu.com/t/understanding-apparmor-user-namespace-restriction/58007 , https://bugs.launchpad.net/bugs/2046477 , https://github.com/actions/runner-images/issues/10443

## Remote cache, CI, GitHub

- [X45] REAPI releases (v2.12.0 latest tag): https://github.com/bazelbuild/remote-apis/releases ; proto: https://raw.githubusercontent.com/bazelbuild/remote-apis/main/build/bazel/remote/execution/v2/remote_execution.proto
- [X46] bazel-remote README (SHA-256 keys, backends, auth) and releases (v2.6.4): https://github.com/buchgr/bazel-remote
- [X47] R2 pricing: https://developers.cloudflare.com/r2/pricing/ ; limits: https://developers.cloudflare.com/r2/platform/limits/ ; conditional operations **(secondary)**: https://developers.cloudflare.com/r2/api/s3/conditional-operations/
- [X48] Checks API (50 annotations per request): https://docs.github.com/en/rest/checks/runs
- [X49] SARIF support and limits: https://docs.github.com/en/code-security/code-scanning/integrating-with-code-scanning/sarif-support-for-code-scanning
- [X50] About code scanning (private repos need Code Security): https://docs.github.com/en/code-security/code-scanning/introduction-to-code-scanning/about-code-scanning
- [X51] REST rate limits: https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- [X52] Ruleset rules: https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets
- [X53] Custom properties: https://docs.github.com/en/organizations/managing-organization-settings/managing-custom-properties-for-repositories-in-your-organization
- [X54] Actions limits (256 matrix jobs): https://docs.github.com/en/actions/reference/limits
- [X55] Dependency caching limits: https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching
- [X56] Actions OIDC: https://docs.github.com/en/actions/reference/security/oidc
- [X57] Copier releases (v9.19.1): https://github.com/copier-org/copier/releases ; updating: https://copier.readthedocs.io/en/stable/updating/ ; configuring: https://copier.readthedocs.io/en/stable/configuring/
- [X58] EDPB Guidelines 2/2023 v2.0 (2024-10-07): https://edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf
- [X59] CNIL audience measurement exemption: https://www.cnil.fr/fr/cookies-solutions-pour-les-outils-de-mesure-daudience
- [X60] Trunk flaky detection: https://docs.trunk.io/flaky-tests/detection
- [X61] dist releases (v0.34.0): https://github.com/axodotdev/cargo-dist/releases ; cargo-zigbuild (v0.24.1): https://github.com/rust-cross/cargo-zigbuild/releases ; cross: https://github.com/cross-rs/cross/releases
- [X62] Artifact attestations: https://docs.github.com/en/actions/concepts/security/artifact-attestations ; how-to: https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations
- [X63] Cargo unstable `trim-paths`: https://doc.rust-lang.org/cargo/reference/unstable.html ; reproducible builds for Rust: https://reproducible-builds.org/docs/rust/
- [X64] Turborepo LICENSE (MIT): https://github.com/vercel/turborepo/blob/main/LICENSE ; Nx LICENSE (MIT): https://github.com/nrwl/nx/blob/master/LICENSE
- [X65] moon releases (v2.6.5, 2026-10-29): https://github.com/moonrepo/moon/releases
- [X66] **(secondary)** moonbase sunset: https://moonrepo.dev/blog/moonbase-sunset
- [X67] Dependabot options (groups, multi-ecosystem-groups): https://docs.github.com/en/code-security/dependabot/dependabot-version-updates/configuration-options-for-the-dependabot.yml-file
- [X68] **(secondary)** no native template sync: https://github.com/orgs/community/discussions/23528
- [X69] GitHub API repository metadata (licence, archived, last push): gitleaks/gitleaks (MIT), trufflesecurity/trufflehog (AGPL-3.0), google/osv-scanner (Apache-2.0), EmbarkStudios/cargo-deny (Apache-2.0), GitoxideLabs/gitoxide (Apache-2.0), modelcontextprotocol/rust-sdk (NOASSERTION), copier-org/copier (MIT): `https://api.github.com/repos/<owner>/<repo>`
- [X70] crates.io API versions: rmcp 3.11.0, gix 0.90.0, tonic 0.14.9, minijinja 3.1.0, cel 0.16.0, starlark 0.14.3, blake3 1.8.7, ignore 0.4.34, globset 0.4.21, notify 9.0.0, clap 4.6.9, miette 7.6.0 (last update 2025-04-27): `https://crates.io/api/v1/crates/<name>`
- [X71] vweevers/hallmark (GPL-3.0, last push 2025-10-17): https://api.github.com/repos/vweevers/hallmark

## Contradictions with the landscape research

Detailed in [13](13-forgotten-and-wrong.md) §C: "no hallmark tool found" (wrong: [X1]–[X5]); `sandbox-exec` deprecation (now verified [X41]); proto data plugins (understated [X7]); Turborepo and Nx licences (now verified MIT [X64]); moonrepo paid offering (discontinued, secondary [X66]); telemetry conventions (opt-out is not appropriate for an EU publisher [X58]); delegate-to-moon recommendation (replaced by import/export, 06 §1).

## Unverified claims in this study

- Trademark status of HALLMARK in classes 9/42 beyond aggregator summaries; EUIPO, WIPO, INPI not searched. Domain registration status (DNS only).
- Whether the npm scope `@bloomery` is free.
- Taplo / Even Better TOML schema directive behaviour; SchemaStore process.
- CEL's adoption in Kubernetes, IAM, Envoy (background knowledge).
- starlark-rust's exact evaluation-limit API.
- Copier templates' reliance on Copier-specific Jinja extensions.
- Real gitleaks release asset names and whether it publishes attestations (the manifest in 05 §3 is illustrative).
- Tool versions used in examples (gitleaks, cargo-nextest, cargo-deny, binaryen, wasm-bindgen, Python).
- Whether proto pins its own version via `.prototools`.
- Corporate proxies as the most common install failure (no statistic).
- DYLD interposition limits under SIP; macOS fs_usage/dtrace requirements; Windows AppContainer/Job objects for builds (not fetched).
- Unprivileged eBPF status, ptrace/seccomp-unotify overhead figures (estimates).
- Whether a "require workflows" ruleset rule still exists; custom properties plan availability; Code Security plan details for private-repo attestations.
- Cloudflare EU-only storage guarantees in Nov 2026.
- Whether bb-browser/BuildBuddy render non-Bazel REAPI actions well; sharing AC with moon.
- `macos-13` runner availability in late 2026.
- JUnit XML as a formal standard.
- Nx `move` generator details; Go import-rule tooling completeness.
- miette vs annotate-snippets current state; rmcp's licence (GitHub reports NOASSERTION).
- Cargo reading `SOURCE_DATE_EPOCH` directly.
- Whether security teams commonly refuse GitHub Apps requesting Administration (practice, not a statistic).
- All effort estimates, cost estimates (R2 worked example) and performance targets: reasoning, not measurement.
