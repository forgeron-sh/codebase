# 05. Toolchains: replacing proto, partly

The owners want Codebase to pin and install toolchains so that a fresh clone needs only the `codebase` binary. This file decides how much of that Codebase should own. Short answer: own the simple downloads (Node, Bun, Deno, single-binary tools), delegate the toolchains that already manage themselves well (Rust to rustup, Go to `GOTOOLCHAIN`, Python to uv), and treat the whole thing as a supply-chain product, because a tool that downloads every toolchain becomes the most attractive target in the repository.

## 1. Prior art: "tools as data" already exists

Verified on 2026-11-22:

- **proto** supports non-WASM plugins written as TOML, JSON or YAML [X7]. Format v1 has per-platform `archive-prefix`, `exe-path`, `checksum-file`, `download-file`, `archs`, `libc`; `[install]` with `download-url`, `checksum-url`, `checksum-public-key` (minisign); `[resolve]` from git tags or a manifest URL; format v2 adds `overrides[]` by semver range [X7]. proto v0.64.0 (14 Nov 2026) records checksums in a lockfile and has `--immutable-lockfile` [X8]. MIT [PR1].
- **aqua's registry** describes packages as YAML (`type: github_release`, Go-template `asset` names, `checksum`, `cosign`, `slsa_provenance`, `minisign`, `github_artifact_attestations`) [X9]; MIT [X9].
- **mise** has backends (packslip, aqua, github, http, cargo, go, npm, pypi, ...) and a `mise.lock` that records url + checksum per platform and can record provenance [X10][X11].
- The landscape research described proto as "WASM plugins, so toolchain support is data" (§10). That understates it: proto's TOML plugins are already the "tools as data" design the owners describe. See [13](13-forgotten-and-wrong.md) §C for the correction.

So "tools as data" is not novel. The novel part would be: one manifest format, one lockfile, verified provenance by default, and the toolchain identity flowing into task cache keys ([06](06-engine.md) §4).

## 2. What to own, what to delegate

| Toolchain | Decision | Why |
| --- | --- | --- |
| **Node.js** | own | tarballs + `SHASUMS256.txt.asc`, a PGP clearsigned file verifiable against the nodejs/release-keys keyring [X14]. Corepack is no longer bundled from Node 25 [X12], so package managers must be pinned separately anyway |
| **Bun** | own | single binary per platform; one x64 binary picks AVX2/AVX-512 at runtime, `-baseline` assets remain aliases; musl builds; glibc ≥ 2.17; Windows 10 1809+ x64/ARM64 [X15] |
| **Deno, pnpm, yarn (standalone)** | own | single binaries or tarballs |
| **Single-binary CLIs** (gitleaks, cargo-deny, cargo-nextest, wasm-bindgen, binaryen, actionlint, oxlint...) | own, via manifests | the long tail where aqua/proto already prove the format |
| **Rust** | **delegate to rustup** | `rust-toolchain.toml` is a standard with components and targets; precedence rules are documented [X21]; Forgeron and Fonderie already rely on it [I1][I2]. Reimplementing component/target installation is weeks for no gain. Caveat: rustup does not yet validate download signatures, only HTTPS [X22] |
| **Go** | **delegate to `GOTOOLCHAIN`** | the `go` command downloads the toolchain named in `go.mod` as a module verified against sum.golang.org [X20]; Codebase only needs a bootstrap `go` ≥ 1.21 |
| **Python** | **delegate to uv** | uv installs CPython from python-build-standalone (now astral-sh, MPL-2.0) [X17][X18]; Codebase pins uv (a single binary, "own" row) and runs `uv python install` |
| **Java** | own later, metadata from foojay Disco API | the API gives `archive_type`, `lib_c_type`, `checksum`, `signature_uri` per JDK package [X23]; not in v1 |
| **.NET, Swift, Ruby** | not in v1 | |

Delegation is not abdication: for delegated toolchains Codebase still (a) checks the pin is exact and present (`check`), (b) verifies the manager exists and reports its version (`doctor`), (c) includes the resolved toolchain identity in cache keys (rustc `-vV` output hash, `go version`, `python --version` + implementation), (d) can run the manager's install (`codebase setup` calls `rustup toolchain install` with the file's channel).

This is DEC-0018. Counter-argument: "one binary, nothing else" is broken for Rust (rustup must be installed). Answer: rustup is the Rust ecosystem's own installer; Forgeron already documents "put rustup's proxies first on PATH" [I1]. Codebase's `doctor` detects the Homebrew-cargo trap the Forgeron comment mentions (Homebrew's cargo ignores `rust-toolchain.toml`) [I1] and says how to fix it. What would change my mind: rustup stagnating or a customer requirement for signature-verified Rust downloads, which rustup lacks [X22].

## 3. Tool manifest format

Own format (DEC-0019), close to proto v2's TOML so authors can translate, with an **importer from the aqua registry** (MIT) for breadth. Not consuming aqua at runtime: its asset templates are Go templates (`{{trimV .Version}}` [X9]), and a dependency on another project's registry semantics at runtime is a moving target.

```toml
# tools/gitleaks.toml  (in the official tool registry repo, or inline in a policy repo)
schema = 1
name = "gitleaks"
homepage = "https://github.com/gitleaks/gitleaks"
licence = "MIT"
bins = ["gitleaks"]

[versions]
source = "github-releases"
repo = "gitleaks/gitleaks"
tag = "v{version}"

[[artifact]]
platforms = ["darwin-arm64", "darwin-x64", "linux-arm64", "linux-x64"]
url = "https://github.com/gitleaks/gitleaks/releases/download/v{version}/gitleaks_{version}_{os}_{arch}.tar.gz"
os = { darwin = "darwin", linux = "linux" }
arch = { arm64 = "arm64", x64 = "x64" }
archive = "tar.gz"
bin_path = "gitleaks"

[[artifact]]
platforms = ["windows-x64"]
url = "https://github.com/gitleaks/gitleaks/releases/download/v{version}/gitleaks_{version}_windows_x64.zip"
archive = "zip"
bin_path = "gitleaks.exe"

[verify]
checksums = { url = "https://github.com/gitleaks/gitleaks/releases/download/v{version}/gitleaks_{version}_checksums.txt", format = "sha256sum" }
provenance = { kind = "github-attestation", repo = "gitleaks/gitleaks", signer_workflow = "gitleaks/gitleaks/.github/workflows/release.yml" }   # if published; else omitted
```

(The artifact names above illustrate the format; the real gitleaks asset names and whether it publishes attestations are **unverified**.)

Templating is deliberately tiny: `{version}`, `{os}`, `{arch}`, `{libc}`, `{ext}`, with mapping tables. No expression language in manifests.

Platform identifiers: `darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl`, `windows-x64`, `windows-arm64`. `linux-x64` without libc means "static or either".

## 4. Version resolution

- In `codebase.toml`, versions are **exact** (02 §3.6). Aliases (`lts`, `latest`) are accepted only by `codebase tool add node@lts`, which resolves and writes the exact version. A repository never resolves at run time: that would make two clones of the same commit run different toolchains.
- Resolution sources: GitHub releases API, a JSON index (Node's `index.json`), git tags. Cached 24 h.
- `codebase tool outdated` lists newer versions; updating pins is Renovate's job (a Renovate custom manager regex for `codebase.toml` is a doc page, not code).

## 5. The lockfile and verification

```toml
# codebase.lock (tools section)
[[tool]]
name = "node"
version = "24.21.0"
manifest = "sha256:7d1f…"                      # the tool manifest used, so a changed manifest is visible

[tool.platform.darwin-arm64]
url = "https://nodejs.org/dist/v24.21.0/node-v24.21.0-darwin-arm64.tar.gz"
sha256 = "…"
verified = ["checksums:pgp:nodejs-release-keys"]

[tool.platform.linux-x64-gnu]
url = "…"
sha256 = "…"
verified = ["checksums:pgp:nodejs-release-keys"]
```

Rules:

1. **The lock records every platform the repo declares** (`[toolchain] platforms = [...]`, default: the five common ones), so a macOS developer's `codebase tool add` produces a lock that CI on Linux verifies. This is the mise.lock bar [X11].
2. **Install verifies the artifact against the lock's sha256, always.** Network checksums and signatures are verified only when the lock entry is *created* or *updated*. Then the lock is the trust anchor, committed and reviewed.
3. **Trust on first use is explicit**: when no signature or provenance exists, the entry says `verified = ["tofu"]`, `codebase check` reports it as `info`, and an org policy can forbid TOFU (`[policy.tools] allow_tofu = false`).
4. **Verification methods supported**, in order of preference: GitHub artifact attestations (SLSA provenance v1 predicate [X24][X25]), Sigstore bundles (sigstore-rs 0.15.0, Apache-2.0, explicitly "not stable until 1.0" [X26]), minisign (`minisign-verify` crate, MIT, verify-only [X27]), PGP-signed checksum files (Node). For Rust, Sigstore verification is the weak link: either depend on a pre-1.0 crate or shell out to `gh attestation verify` / `cosign`. technology check TC-08.
5. `codebase install --frozen` fails if the lock lacks the current platform (CI mode), like proto's `--immutable-lockfile` [X8].

## 6. Activation: shims, PATH injection, or `codebase exec`

| Mode | How | Pros | Cons |
| --- | --- | --- | --- |
| `codebase run` / `codebase exec -- cmd` | Codebase builds PATH for the child | exact, per-directory, no global state, works in CI | users must prefix commands |
| shell hook (`eval "$(codebase activate zsh)"`) | prompt hook rewrites PATH on `cd` | transparent in terminals | IDEs, GUI apps, non-interactive shells miss it |
| shims | a launcher named `node` resolves the version by directory | works everywhere incl. IDEs | a process per invocation (≈1–5 ms), Windows pain, hard to debug |

Decision (DEC-0020): **`codebase exec`/`run` is the primary path; the shell hook is the default for interactive use; shims are opt-in** (`codebase shims install`) for IDEs. Inside tasks, PATH is always constructed by the engine, never inherited: the toolchain identity in the cache key is the toolchain actually on PATH.

Windows shims: the converged answer is a small native `.exe` launcher copied or hard-linked per tool name, reading its own filename. proto moved from `.cmd`/`.ps1` (which broke tools expecting a real `.exe`) to a native `proto-shim.exe`, and to hard links in v0.64 (secondary [X29][X8]); mise copies `mise-shim.exe` by default and documents an "old shim survives update" issue [X28]. Codebase ships a `codebase-shim` binary (tiny, no tokio) and hard-links it, with copy fallback across volumes. Never `.cmd`.

## 7. Store layout

```text
$CODEBASE_HOME (default: ~/.local/share/codebase, %LOCALAPPDATA%\codebase on Windows)
  tools/
    node/24.21.0/darwin-arm64/    extracted, read-only after install
    .downloads/<sha256>           verified archives (kept for offline reinstall, GC'd)
  shims/
  cas/  ac/  layers/              (06 §5, 04 §6)
  locks/                          machine-wide locks (06 §10)
```

Install is atomic: download to `.downloads/tmp-*`, verify, extract into `tools/<name>/<ver>/.tmp-<rand>/`, fsync, rename. A crash leaves only temp directories, cleaned at next start. Concurrent installs of the same tool by two worktrees coordinate through a per-tool file lock; the loser waits and reuses. Archive extraction applies the rules of [07](07-sandbox-and-trust.md) §6 (no absolute paths, no `..`, no symlinks escaping the root, no device files).

## 8. Offline mode, mirrors, proxies

- `CODEBASE_OFFLINE=1` or `--offline`: no network; installs from `.downloads` only; resolution refused with a clear error.
- **Mirrors** (companies): `[tools.mirror] "https://nodejs.org/dist/" = "https://artifactory.acme.internal/nodejs/"` prefix rewrites, in the user's config or the org policy (never only in the repo, since mirrors are infrastructure). The lock keeps canonical URLs and sha256; a mirror serving a different byte stream fails verification, which is the point.
- **Proxies**: honour `HTTPS_PROXY`, `NO_PROXY`; custom CA bundles via `SSL_CERT_FILE` and the OS store (rustls with `rustls-native-certs`; corporate TLS interception breaks pinned-root clients otherwise). Corporate proxies are the most common install failure of developer tools in companies (background knowledge, **unverified** as a statistic), so `codebase doctor --network` tests each configured host and prints which proxy/CA was used.
- **Private tools**: manifests may use `auth = "github-token"` or `auth = "netrc"`; tokens come from the environment or the OS keychain, never from the repo.

## 9. Ecosystem specifics and gotchas

- **Node**: no Corepack from v25 [X12], so pin the package manager as a tool (`bun = "1.4.3"`) and check `package.json#packageManager` matches. LTS lines in Nov 2026: 26, 24, 22; annual cycle from v27 [X13]. Native addons built against one Node ABI break when the pin changes: include Node's major in keys of tasks that compile addons.
- **Bun**: `bun.lock` (text) is the default since 1.2 [X16]; a repo with `bun.lockb` is on the old binary format: a rule in the ts layer. Bun needs SSE4.2 [X15]: `doctor` warns on old CPUs.
- **Python**: never use the system Python for tasks; `uv run` inside tasks; `uv.lock` is cross-platform [X18]; PEP 751 `pylock.toml` is Final [X19] and uv can export it, so the Python layer's rule can accept either. python-build-standalone builds differ from distro Pythons (no system `ssl` linkage); tasks that rely on system libraries must say so.
- **Go**: `GOTOOLCHAIN=local` disables auto-download; `GOSUMDB=off` makes toolchain downloads fail, and GOPRIVATE does not apply to toolchains [X20]. In air-gapped companies, Go toolchains must come through GOPROXY. Codebase's `doctor` explains this rather than working around it.
- **Rust**: `doctor` checks that `cargo` resolves to a rustup proxy (`rustup which cargo`), not Homebrew's.
- **Java** (later): JAVA_HOME must be set for the task, not only PATH.
- **musl**: Alpine and distroless CI images need `-musl` artifacts; many tools do not publish them. The manifest's platform list makes the absence explicit at `tool add` time, not at CI time.

## 10. Bootstrap and self-update

```sh
curl -fsSL https://<domain>/install.sh | sh          # verifies the binary's minisign signature with an embedded key
irm https://<domain>/install.ps1 | iex               # Windows
brew install <tap>/codebase · cargo binstall … · npx @<scope>/codebase (shim package)
```

- The repository pins Codebase itself: `[codebase] version = "0.9.3"` in `codebase.toml`. A different installed version re-execs the pinned one from the store (downloaded and verified like any tool). This is how a fleet moves Codebase versions through `update` PRs instead of "everyone upgrade now". proto pins itself the same way via `.prototools` (background knowledge, **unverified**).
- `codebase self update` downloads the latest release, verifies its minisign signature and GitHub attestation, and replaces the binary atomically (rename on Unix; on Windows rename the running exe to `.old` and delete on next start).
- The installer and self-update never run with elevated privileges; install into the user's home by default.
- For CI: a GitHub Action `bloomery-sh/setup-codebase` that reads the pin from `codebase.toml`, caches the store with `actions/cache` keyed by `codebase.lock`, and runs `codebase install --frozen` (08 §6). This also removes the duplicated pins Forgeron has in `.github/actions/setup/action.yml` [I1].

## 11. Decisions of this file

1. **Own Node, Bun, Deno and single-binary tools; delegate Rust to rustup, Go to GOTOOLCHAIN, Python to uv** (DEC-0018). Counter: three external managers contradict "embed everything". Answer: each is the ecosystem's official mechanism and better maintained than a reimplementation would be; Codebase owns the pin, the check and the cache identity.
2. **Own manifest format, close to proto v2, with an aqua importer; lock per platform with sha256 and provenance** (DEC-0019). Counter: just consume aqua's registry. Rejected for runtime coupling to Go-template semantics; reconsider if maintaining manifests becomes a burden (TC-09).
3. **`exec`/`run` first, shell hook for terminals, shims opt-in; native `.exe` launcher on Windows** (DEC-0020).
4. **TOFU is visible and forbiddable; the lock is the trust anchor; installs always verify sha256.**
5. **Codebase pins its own version per repository.**
6. **Not in tier 1.** Tier 1 checks pins and delegates installs to whatever the repo uses today (proto, mise, rustup). Own installs arrive in tier 3 ([12](12-roadmap.md)).
