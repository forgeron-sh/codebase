# Tool manifests of Codebase

The manifests here are written from the primary sources of each tool, never from memory (DEC-0018, DEC-0019). Each one is checked by `crates/codebase/tests/registry.rs` against a table written by hand from the evidence below, and installed from the real downloads by the network tests of CI (`crates/codebase/tests/node_real.rs`, `bun_real.rs`, `oxfmt_real.rs`, `prettier_real.rs`, `.github/workflows/tools-real.yml`).

How a repository gets a manifest is not settled yet (a copy, a layer, a registry repository of its own). For now, copy the file into `tools/` of the repository and pin a version:

```sh
cp registry/tools/node.toml path/to/repository/tools/node.toml
cd path/to/repository
codebase tool add node@24.22.3
codebase setup
codebase exec -- node --version
```

The format of a manifest is in `docs/tools.md`.

## `node.toml`: Node.js, npm and npx

Read on 2026-11-30, by the coder of MIS-0029, from `https://nodejs.org`:

- `https://nodejs.org/dist/index.json`: the list of versions (the `versions` source, `path = "version"`). Its entries write the version with a `v` (`"version":"v24.22.3"`); Codebase writes it without (`node@24.22.3`), and the URLs of the manifest add the `v` back (`/dist/v{version}/node-v{version}-...`). `node@v24.22.3` is refused by `tool add` as not an exact version. The list is not sorted by stability: on that day its first entry was `v27.0.0-alpha.0.2.0`; the newest entry with `lts` set was `v26.13.1` ("Lithium", 2026-11-10). `v24.22.3` is "Krypton", 2026-11-10, with npm 11.19.1; `v26.13.1` comes with npm 11.20.0.
- `https://nodejs.org/dist/v24.22.3/` and `https://nodejs.org/dist/v26.13.1/`: the files of each release, and their `SHASUMS256.txt` (the `[verify] checksums` file, in the `sha256sum` format).
- The 14 archives below, downloaded to a scratch directory outside the repository (none is committed), each checked with `sha256sum -c` against its line of `SHASUMS256.txt` (all OK), then listed (`tar tvzf`, and the entries of each zip).
- The `LICENSE` file at the top of the `linux-x64` archive of v24.22.3: "Node.js is licensed for use as follows" followed by the MIT licence text (`licence = "MIT"`); the same file lists the licences of the components Node bundles, which are theirs.

### Platforms

nodejs.org publishes a `tar.gz` (and a `tar.xz`) for macOS and Linux and a `zip` (and a `7z`) for Windows. The manifest uses `tar.gz` and `zip` only: Codebase does not extract `tar.xz` (NB-0022) and never reads `7z`, `msi` or `pkg`.

| Platform | Asset | Archive |
| --- | --- | --- |
| `darwin-arm64` | `node-v<version>-darwin-arm64.tar.gz` | tar.gz |
| `darwin-x64` | `node-v<version>-darwin-x64.tar.gz` | tar.gz |
| `linux-x64-gnu` | `node-v<version>-linux-x64.tar.gz` | tar.gz |
| `linux-x64-musl` | `node-v<version>-linux-x64-musl.tar.gz` | tar.gz |
| `linux-arm64-gnu` | `node-v<version>-linux-arm64.tar.gz` | tar.gz |
| `windows-x64` | `node-v<version>-win-x64.zip` | zip |
| `windows-arm64` | `node-v<version>-win-arm64.zip` | zip |

Not listed:

- `linux-arm64-musl`: nodejs.org/dist publishes no musl archive for arm64 (neither release has a `linux-arm64-musl` file, and `index.json` lists `linux-x64-musl` only). A repository whose contract lists it gets the line "not locked for linux-arm64-musl: the manifest has no artifact for it".
- `linux-x64` and `linux-arm64` ("either libc"): the glibc build needs glibc and the musl build is a separate archive, so neither is "either libc".
- The other systems nodejs.org publishes (`aix-ppc64`, `linux-ppc64le`, `linux-s390x`) are not platforms of Codebase.

### The lines of `SHASUMS256.txt`

v24.22.3 (the copy of the whole file is `tests/fixtures/registry/node-v24.22.3-SHASUMS256.txt`):

```text
ff6e17d4874b76d272212b908cc020d6e815fba5a6c7eaaa06add725840307fd  node-v24.22.3-darwin-arm64.tar.gz
977614af0504c81045e7fd85596dbca0e5f951b96681516dadafedcca8c447f7  node-v24.22.3-darwin-x64.tar.gz
261af2af250dfd7e9f25cf151d1b2713a0adf8f10a9ad116c4947f68627affe8  node-v24.22.3-linux-arm64.tar.gz
5499b663f62c72093715da98f4aea6f83427ad8bab9cf9c75f0924e0e456ce14  node-v24.22.3-linux-x64-musl.tar.gz
061ec3e3062115705b56b51fa9cc330ab50d34b6969387d4e4b1a50c6809acc2  node-v24.22.3-linux-x64.tar.gz
b3cc74a295b39d4f273271e96f58c06dd2b35757ca12abec64c7d0598b434f14  node-v24.22.3-win-arm64.zip
e612af99f626ab415ea225af6bce5c971feb448cb5cae250bb1c3fa50c5f7d9f  node-v24.22.3-win-x64.zip
```

v26.13.1:

```text
aec2514ea1ceb2ba52455e9ec65986f6749a06dd759e5db2a72e6889668c9735  node-v26.13.1-darwin-arm64.tar.gz
82bb96078a24ca50b9c9a38f2379e6be6d87171fcd400fc14c8934b3bce96e2f  node-v26.13.1-darwin-x64.tar.gz
80a330b35415382878df18d41afbd106ea89bfb3be0087d6608e289a14c5cc7d  node-v26.13.1-linux-arm64.tar.gz
baa23b6ecd8555804bf7a4e8702f1637203916a10d286d3ee16fce8bf5637b83  node-v26.13.1-linux-x64-musl.tar.gz
518674de2b621728a5e4486f5fb3b7d2900bb3cc4aa97969edaa463db99f9778  node-v26.13.1-linux-x64.tar.gz
181ebe431b90787113a9e4fc80d38ce86d37888a353a0386de44d2872e48cb97  node-v26.13.1-win-arm64.zip
e2edda75bfb089654705cf65a13b58933bfd5f57148e8ebda916f58a2474f1f7  node-v26.13.1-win-x64.zip
```

Each line is `<64 lowercase hex>  <name>` (two spaces), the format Codebase reads. The file also lists the `tar.xz`, `7z`, `msi` and `pkg` files and, for Windows, `win-x64/node.exe` and the like: each asset of the manifest is named on exactly one line.

### Inside the archives

Read in all 14 archives (both versions, every platform above). Each archive holds one top folder, named as the archive without its extension: `node-v<version>-<os>-<arch>` (`node-v<version>-linux-x64-musl` for musl, `node-v<version>-win-<arch>` for Windows).

| Platform | `node` (`bin_path`) | `npm`, `npx` |
| --- | --- | --- |
| macOS, Linux (5 platforms) | `node-v<version>-<os>-<arch>[-musl]/bin/node`, a regular file, mode 755 | `bin/npm` and `bin/npx`, symbolic links to `../lib/node_modules/npm/bin/npm-cli.js` and `../lib/node_modules/npm/bin/npx-cli.js`, scripts starting with `#!/usr/bin/env node` |
| Windows (2 platforms) | `node-v<version>-win-<arch>/node.exe`, at the top of the folder | `npm.cmd`, `npx.cmd` (and `npm`, `npx` shell scripts, `npm.ps1`, `npx.ps1`) next to `node.exe`; `npm.cmd` runs `%~dp0\node.exe` with `node_modules\npm\bin\npm-cli.js` |

So one `bin_path` per artifact names `node`, and its directory, which `codebase exec` puts on PATH, holds `npm` and `npx` too. v24.22.3 also has `corepack` in the same places; v26.13.1 has none (corepack is no longer bundled from Node 25, `design/05` section 2).

### What is checked, and what is not

- Checked by Codebase: the SHA-256 of each download against its line of `SHASUMS256.txt`, when the lock entry is made (`verified = ["checksums:sha256sum"]`), then against the lock on every install.
- Not checked: the PGP signature of `SHASUMS256.txt` (`SHASUMS256.txt.asc`, `SHASUMS256.txt.sig`) against the Node.js release keys. Codebase does not verify it yet (NB-0018), so the manifest declares no `provenance`: a declared kind that nothing checks would print as unverified on every install. The coder did not verify it either.
- Run on 2026-11-30 from the real downloads (`node_real`): on Linux x64 glibc (the coder's machine and CI), macOS arm64 and Windows x64 (CI): `tool add` for the seven platforms, `setup`, `exec -- node --version` (`v24.22.3`), `exec -- npm --version` and `exec -- npx --version` (`11.19.1`; on Windows through `npm.cmd` and `npx.cmd`), `exec -- node` printing a path inside the store, and `setup --frozen --offline`. `exec --strict -- node` passes on Linux and macOS and aborts on Windows (most likely because Node needs `SystemRoot`, which the allowlist of `--strict` does not keep: NB-0033, NB-0045).
- Unverified: that the binaries of `darwin-x64`, `linux-x64-musl`, `linux-arm64-gnu` and `windows-arm64` run (their archives were listed, not run; CI has no runner for them).
- `latest`: since MIS-0031, `codebase tool add node@latest` resolves the newest release listed by `index.json` (the highest `X.Y.Z` without a pre-release part, by the rule of `docs/tools.md`), which is not the newest LTS; `codebase tool outdated` compares the pin with the same answer. A range is never resolved.

## `bun.toml`: Bun

Read on 2026-11-30, by the coder of MIS-0032:

- `git ls-remote --tags --refs https://github.com/oven-sh/bun`: 268 tags. The releases are tagged `bun-v<version>`, the newest `bun-v1.4.5`, the newest of the previous minor line `bun-v1.3.14`; the repository also holds `v0.1.1`, `v0.0.0`, `v0.0.0-19` to `-21`, `canary`, `build-8`, `bun-build-`, `bun-build-8`, `not-quite-v0`, `09-07-231835-2021` and `consolidation-step-*-green`. Without a template, `latest` would be `0.1.1` (NB-0049); the manifest's `tag = "bun-v{version}"` keeps the `bun-v` tags only. The GitHub API and `/releases/latest` were not reachable from the coder's environment and are not used: the versions source is `git-tags`.
- `https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/SHASUMS256.txt` and the same file of `bun-v1.3.14`: the `[verify] checksums` file, in the `sha256sum` format (the copy of the 1.4.5 file is `tests/fixtures/registry/bun-v1.4.5-SHASUMS256.txt`). `SHASUMS256.txt.asc` exists and is not verified.
- The 24 archives below (12 per version: the 8 of the manifest and the 4 non-baseline x64 ones, to compare), downloaded from `https://github.com/oven-sh/bun/releases/download/bun-v<version>/<asset>` to a scratch directory outside the repository (none is committed), each checked with `sha256sum -c` against its line of `SHASUMS256.txt` (all OK), then listed (`unzip -Z`). `bun-linux-x64-baseline/bun` of both versions was run by hand on the coder's machine (Linux x64 glibc), outside Codebase: `--version` printed `1.4.5` and `1.3.14`.
- `https://raw.githubusercontent.com/oven-sh/bun/bun-v1.4.5/LICENSE.md`: "Bun itself is MIT-licensed" (`licence = "MIT"`). The same file says that Bun statically links JavaScriptCore and WebKit (LGPL-2), tinycc (LGPL v2.1) and other libraries under their own licences (zstd "dual-licensed under the BSD License or GPLv2 license", BoringSSL, libarchive, ICU and others). `licence` names Bun's own licence, as Node's manifest does; the licences of what it links are theirs. So the binary this manifest installs links LGPL libraries (JavaScriptCore, WebKit, tinycc). The rule "no GPL, AGPL or LGPL" of `AGENTS.md` and `docs/tools.md` covers the dependencies built into Codebase, not the tools a repository downloads and runs, and a manifest's `licence` names the tool's own licence: Bun stays. This was the owner's delegated decision of 2026-12-01 (MIS-0036, NB-0050; the question was raised in `work/missions/MIS-0032-bun-manifest/report.md`).
- `https://bun.com/docs/installation` (the same text as `docs/installation.mdx` of the repository's main branch, fetched from `raw.githubusercontent.com`): "Bun ships a single x64 binary per platform. It targets the Nehalem microarchitecture (SSE4.2) and selects AVX2/AVX-512 code paths at runtime [...] The `-baseline` release assets [...] are kept as aliases of the single x64 binary for backward compatibility with older install scripts"; Bun does not support x64 CPUs without SSE4.2, needs glibc 2.17 or newer for its glibc builds, macOS 13.0 or later and Windows 10 version 1809 or later.
- `https://bun.com/blog/bun-v1.4.0` (published 2026-08-20): "x64 releases now ship only the baseline build. The separate build compiled with `-march=haswell` is gone. The `-baseline` download URLs and npm packages still exist and contain the same binary." `https://bun.com/blog/bun-v1.4.5` (published 2026-11-19): a security release.

### Baseline or not, on x64

The manifest takes the `-baseline` assets for `darwin-x64`, `linux-x64-gnu`, `linux-x64-musl` and `windows-x64`. Bun's own sources above say that from 1.4.0 the non-baseline x64 asset is the same binary and runs on every x64 CPU Bun supports, and the archives agree: in 1.4.5 the `bun` (`bun.exe`) of each non-baseline x64 zip has the same SHA-256 as the one of its `-baseline` zip (only the folder name differs, so the zips differ). That holds from 1.4.0 only: in 1.3.14 the Linux and Windows non-baseline binaries differ from the baseline ones (the `-march=haswell` build the 1.4.0 notes retire, which needs AVX2), and only macOS x64 has the same binary in both. A manifest serves every version a repository may pin, so the asset that runs on every x64 CPU Bun supports at every version is the `-baseline` one: the most conservative choice that works, as the owner's standing instruction asks. If Bun stops publishing the `-baseline` aliases, `tool add` of a new version fails on a missing download (an error, not a binary that crashes on an older CPU), and the manifest is changed then. `codebase doctor` warns on an x64 CPU without SSE4.2 (CBK-0515).

### Platforms

Every concrete platform of Codebase has a zip in both releases:

| Platform | Asset | `bun` in the zip (`bin_path`) |
| --- | --- | --- |
| `darwin-arm64` | `bun-darwin-aarch64.zip` | `bun-darwin-aarch64/bun` |
| `darwin-x64` | `bun-darwin-x64-baseline.zip` | `bun-darwin-x64-baseline/bun` |
| `linux-x64-gnu` | `bun-linux-x64-baseline.zip` | `bun-linux-x64-baseline/bun` |
| `linux-x64-musl` | `bun-linux-x64-musl-baseline.zip` | `bun-linux-x64-musl-baseline/bun` |
| `linux-arm64-gnu` | `bun-linux-aarch64.zip` | `bun-linux-aarch64/bun` |
| `linux-arm64-musl` | `bun-linux-aarch64-musl.zip` | `bun-linux-aarch64-musl/bun` |
| `windows-x64` | `bun-windows-x64-baseline.zip` | `bun-windows-x64-baseline/bun.exe` |
| `windows-arm64` | `bun-windows-aarch64.zip` | `bun-windows-aarch64/bun.exe` |

Read in all 16 archives of the manifest (both versions, every platform): each zip holds one folder, named as the zip without `.zip`, and in it one file, `bun` (mode 755 in the macOS and Linux zips) or `bun.exe` on Windows. The asset names are the same in 1.3.14 and 1.4.5. Not listed: `linux-x64` and `linux-arm64` ("either libc"; the glibc and musl builds are separate zips), the `-profile` builds, and the FreeBSD and Android builds, which are not platforms of Codebase.

### The lines of `SHASUMS256.txt`

1.4.5:

```text
b5d6bc2e13caf14e57c89661e89efd073ff16165b41bfe43882616410609cd10  bun-darwin-aarch64.zip
fb0121739a7e80e7511b6bfe4d2116422b48ba18a013acadef0c425348e95891  bun-darwin-x64-baseline.zip
d655765d3a0c0fdf707e27c7aa1a4f2c84f1bbc1f759db7e6e3d3c5be414396c  bun-linux-aarch64-musl.zip
18656a3bf0ea5641f5796ae4213b75255579a70a0fded2f337933785568cdf84  bun-linux-aarch64.zip
dcb23a18a1c2fff12d57bcef696dbbb42eb67fde29f43816ecb595459a24c463  bun-linux-x64-baseline.zip
96fb94108eed872ff623ed39007d6b5699a83a5d0086fcfba84921c18145e3e6  bun-linux-x64-musl-baseline.zip
41f57d49c3c6811888d9633c569e40b4eb1f7e92b5e5336e3abd3af03187d77a  bun-windows-aarch64.zip
3c081c73865e7a3453a9d514cc2ba3d699880621bcf67bb17241ff5194cb1d4b  bun-windows-x64-baseline.zip
```

1.3.14:

```text
d8b96221828ad6f97ac7ac0ab7e95872341af763001e8803e8267652c2652620  bun-darwin-aarch64.zip
3e35ad6f53971a9834bf9e6786e2adf72b5f1921cc9a9c5fde073d2972944076  bun-darwin-x64-baseline.zip
b98e0ad3625c5c00d1d5b5ff55605c7adddbfae151861e68ade57b2d3b8703bb  bun-linux-aarch64-musl.zip
a27ffb63a8310375836e0d6f668ae17fa8d8d18b88c37c821c65331973a19a3b  bun-linux-aarch64.zip
a063908ae08b7852ca10939bbdc6ceed3ddabce8fb9402dce83d65d73b36e6c7  bun-linux-x64-baseline.zip
56a7d6806cf155536c0178f0ea5fbd098e684fa509ebdb4fc0a7e19fb65382dc  bun-linux-x64-musl-baseline.zip
89841f5a57f2348b67ec0839b718f4bf4ea7d07c371c9ba4b77b6c790f918953  bun-windows-aarch64.zip
538f9c846355d9e847b2671bc00c47da4229a0befb24df3282b739770f3b475f  bun-windows-x64-baseline.zip
```

Each line is `<64 lowercase hex>  <name>` (two spaces); the file has no newline after its last line. It also lists the non-baseline x64 zips, the `-profile` zips and the FreeBSD and Android builds; each asset of the manifest is named on exactly one line.

### What is checked, and what is not

- Checked by Codebase: the SHA-256 of each download against its line of `SHASUMS256.txt`, when the lock entry is made (`verified = ["checksums:sha256sum"]`), then against the lock on every install.
- Not checked: the PGP signature `SHASUMS256.txt.asc` (NB-0018), so the manifest declares no `provenance`; the coder did not verify it either.
- Run from the real downloads by `bun_real` in CI only, on 2026-11-30 at commit 5fd4d25 (`tools-real`, job `bun`): Linux x64 glibc (job 142079203046), macOS arm64 (job 142079202404) and Windows x64 (job 142079202937), 2 of 2 tests passed on each. The tests cover `tool add bun@latest` through `git ls-remote`, `tool add bun@1.4.5` for the eight platforms, `setup`, `exec -- bun --version`, `exec --strict -- bun -e`, a `codebase run` task running `bun -e` under the strict environment, and `setup --frozen --offline`.
- Not run on the coder's machine: `bun_real` stopped at its first download there (CBK-0460, "invalid peer certificate: UnknownIssuer"), because that environment's proxy re-signs `github.com` and `release-assets.githubusercontent.com` and Codebase trusts the built-in Web PKI roots only (NB-0050). Two things worked locally: `tool add bun@latest` resolved `1.4.5` from the tags through `git ls-remote`, and `bun-linux-x64-baseline/bun --version` was run by hand on the extracted archives of 1.4.5 and 1.3.14. Nothing else is claimed for the local machine.
- Unverified: that the binaries of `darwin-x64`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl` and `windows-arm64` run (their archives were listed and checked, not run; CI has no runner for them); that the 1.3.14 binaries other than `linux-x64-gnu` run.

## `oxfmt.toml`: oxfmt

Read on 2026-12-07, by the coder of MIS-0101:

- `git ls-remote --tags --refs https://github.com/oxc-project/oxc.git`: the releases of oxfmt are tagged `oxfmt_v<version>` (`oxfmt_v0.80.0`, `oxfmt_v0.81.0`, `oxfmt_v0.82.0`, the newest); the repository also holds the tags of oxlint, of the crates and of the old `v0.1.1`-style releases, which `tag = "oxfmt_v{version}"` passes over. `https://registry.npmjs.org/oxfmt` agrees: `latest` is `0.82.0`, licence `MIT`, `repository` `oxc-project/oxc`.
- The assets of `oxfmt_v0.82.0`: the GitHub API of the repository could not be read from the coder's session, so each asset was requested by name (`https://github.com/oxc-project/oxc/releases/download/oxfmt_v0.82.0/<asset>`, `HEAD`, 200 or 404) and the eight below downloaded to a scratch directory outside the repository (none is committed), then listed (`tar tzf`, `unzip -Z1`) and hashed. `SHASUMS256.txt`, `checksums.txt`, `sha256sums.txt` and `<asset>.sha256` are 404: **the release publishes no checksum file**. A signature or an attestation was not looked for beyond that.
- `https://raw.githubusercontent.com/oxc-project/oxc/oxfmt_v0.82.0/LICENSE`: "MIT License", VoidZero Inc. and contributors (`licence = "MIT"`).
- `https://oxc.rs/docs/guide/usage/formatter/cli.html` and `config.html` and `config-file-reference.html`: `oxfmt [-c PATH] [PATH]...`; `--list-different` ("List files that would be changed"); `--check`; `-c` takes `.json`, `.jsonc`, `.ts` and others and "also disables nested config lookup"; the keys `printWidth` (default 100), `tabWidth` (2), `useTabs` (false), `singleQuote` (false), `endOfLine` (`"lf"`, `"crlf"` or `"cr"`, default `"lf"`; "`auto` is not supported"); `.editorconfig` is read for what the config does not say, and the config overrides it. Run with the real binary: `endOfLine = "auto"` prints `Failed to parse configuration.` and `unknown variant `auto`, expected one of `lf`, `crlf`, `cr`` and exits 1 (`crates/codebase-diagnostic/tests/fixtures/oxfmt/oxfmt-0.82.0-bad-config.stderr.txt`).
- oxfmt is below 1.0: its options and its output can change at any minor version, so the engine is certified at 0.82.0 only.

### Platforms and the binary

| Platform | Asset | Archive | `bin_path` |
| --- | --- | --- | --- |
| `darwin-arm64` | `oxfmt-aarch64-apple-darwin.tar.gz` | tar.gz | `oxfmt-aarch64-apple-darwin` |
| `darwin-x64` | `oxfmt-x86_64-apple-darwin.tar.gz` | tar.gz | `oxfmt-x86_64-apple-darwin` |
| `linux-x64-gnu` | `oxfmt-x86_64-unknown-linux-gnu.tar.gz` | tar.gz | `oxfmt-x86_64-unknown-linux-gnu` |
| `linux-x64-musl` | `oxfmt-x86_64-unknown-linux-musl.tar.gz` | tar.gz | `oxfmt-x86_64-unknown-linux-musl` |
| `linux-arm64-gnu` | `oxfmt-aarch64-unknown-linux-gnu.tar.gz` | tar.gz | `oxfmt-aarch64-unknown-linux-gnu` |
| `linux-arm64-musl` | `oxfmt-aarch64-unknown-linux-musl.tar.gz` | tar.gz | `oxfmt-aarch64-unknown-linux-musl` |
| `windows-x64` | `oxfmt-x86_64-pc-windows-msvc.zip` | zip | `oxfmt-x86_64-pc-windows-msvc.exe` |
| `windows-arm64` | `oxfmt-aarch64-pc-windows-msvc.zip` | zip | `oxfmt-aarch64-pc-windows-msvc.exe` |

Every archive holds one file, at its root, named as the asset without its extension: a native binary (the Linux x64 glibc one is 7.8 MB, mode 755). It has the target triple in its name and a manifest cannot rename it: `bins = ["oxfmt"]` is the name of the tool, and the directory of `bin_path` is what goes on the PATH. The engine of the `ts` layer therefore looks for `oxfmt-*` in the PATH of the task, in a few lines of `sh`. The npm package `oxfmt` is not an option: its `bin/oxfmt` is a script that loads a Node addon (`@oxfmt/binding-*`) and depends on `tinypool`, so one download does not hold it.

### The digests of 2026-12-07

`tests/expect/registry/oxfmt-0.82.0.txt` holds the URL, the archive, the `bin_path` and the SHA-256 (`sha256sum` of the download) of each platform. There is no checksum file to compare them with.

### What is checked, and what is not

- Checked by Codebase: the SHA-256 of the download against the lock on every install. The lock entry says `verified = ["tofu"]`: the first download is trusted. A repository with `[policy.tools] allow_tofu = false` cannot use this manifest.
- Not checked: any signature or attestation of the release.
- Run from the real archive (Linux x64 glibc, the coder's machine): `tool add oxfmt@0.82.0`, `setup` and `codebase run format` on `tests/fixtures/ts-format`, through the loopback server of the tests, serving the archive downloaded with `curl`. The real run, `oxfmt_real` with `CODEBASE_NETWORK_TESTS=1`, stopped at its first download there (CBK-0460, "invalid peer certificate: UnknownIssuer": the session's proxy re-signs `github.com` and Codebase trusts the built-in Web PKI roots only, NB-0050); it is run by CI (`tools-real`, job `oxfmt-prettier`).
- Unverified: that the binaries of every other platform run (their archives were listed and hashed, not run); `latest` through `git ls-remote` (the tags were listed by hand).

## `prettier.toml`: Prettier

Read on 2026-12-07, by the coder of MIS-0101:

- `git ls-remote --tags --refs https://github.com/prettier/prettier.git`: the releases are tagged with the bare version (`3.10.2` is the newest stable; `4.0.0-alpha.9` and the like are pre-releases, which `latest` passes over); the repository also holds `v1.15.0`-style tags and a few words (`list`, `remove`), which `tag = "{version}"` passes over (a `v` before the digits is not an exact version).
- `https://registry.npmjs.org/prettier`: `dist-tags.latest` is `3.10.2`, `next` `4.0.0-alpha.13`; licence `MIT`; `bin` is `{"prettier": "bin/prettier.cjs"}`; no `dependencies`; `engines.node` `>=14`. The tarball `https://registry.npmjs.org/prettier/-/prettier-3.10.2.tgz` (3.3 MB, 56 entries, listed with `tar tzvf`) holds one folder, `package/`, with `bin/prettier.cjs` (mode 644, starts with `#!/usr/bin/env node`), `index.cjs`, the plugins and a `LICENSE` ("Copyright (c) James Long and contributors", MIT). The registry publishes the SHA-1 and the SHA-512 of the tarball in its metadata, no SHA-256 file.
- `https://prettier.io/docs/cli`: `--check` prints `Checking formatting...` and then one `[warn] <path>` line per file; "or use the `--list-different` flag instead", which prints the paths alone, one per line, and exits 1 when there are some (the exit codes are 0, 1 for "something wasn't formatted", 2 for "something's wrong with Prettier"); `--config <path>`; `--no-editorconfig`. `https://prettier.io/docs/options`: `printWidth` (default 80), `tabWidth` (2), `useTabs`, `singleQuote`, `endOfLine` (`lf`, `crlf`, `cr`, `auto`; default `lf` since 2.0.0); `.editorconfig` configures width, indent and so on "unless overridden".

### Platforms

One tarball for every platform: no dependency, no native code. `codebase setup` makes `bin_path` executable on Unix, so `prettier.cjs` runs through its shebang when `node` is on the PATH of the task, which is `node` of `[toolchain.tools]`. **Windows is not listed**: a `.cjs` file is not started by Windows without `node` in front of it, and a manifest can say neither "run with node" nor "add a shim". A repository on Windows has no artifact for `prettier` (`tool add` says so). The program on the PATH is called `prettier.cjs`, not `prettier`: a manifest does not rename it either.

### The digest of 2026-12-07

`1b5f00bec9340b1f41217c4a094f418c6a1401f1549b640f15404fab6a1953bb`, the `sha256sum` of the 3.10.2 tarball (`tests/expect/registry/prettier-3.10.2.txt`).

### What is checked, and what is not

- Checked by Codebase: the SHA-256 of the download against the lock on every install, `verified = ["tofu"]` as for oxfmt. The npm `integrity` and `shasum` of the registry are not read.
- Run from the real tarball (Linux x64 glibc, the coder's machine), with the real Node.js 24.22.3 archive: `tool add node@24.22.3`, `tool add prettier@3.10.2`, `setup` and `codebase run format` on `tests/fixtures/ts-format`, through the loopback server of the tests. The real run, `prettier_real`, stopped at its first download for the reason given for oxfmt (NB-0050); CI runs it.
- Unverified: macOS and the musl and arm64 platforms (the same file, not run there); `latest` through `git ls-remote`.
