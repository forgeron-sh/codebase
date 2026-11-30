# Tool manifests of Codebase

The manifests here are written from the primary sources of each tool, never from memory (DEC-0018, DEC-0019). Each one is checked by `crates/codebase/tests/registry.rs` against a table written by hand from the evidence below, and installed from the real downloads by the network test of CI (`crates/codebase/tests/node_real.rs`, `.github/workflows/tools-real.yml`).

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
- Unverified: that the binaries of `darwin-x64`, `linux-x64-musl`, `linux-arm64-gnu` and `windows-arm64` run (their archives were listed, not run; CI has no runner for them); that `latest` or a range can be resolved from `index.json` (not supported: `tool add` needs an exact version for a `json-index` source).
