# Tool manifests

A tool manifest describes a tool as data: where its versions are listed, which file each platform downloads, where the binary is inside it, and how the download is checked. The format is `design/05` section 3 (DEC-0019); `crates/codebase-tools` reads it, checks it and says which artifact a platform downloads. It reads no network and writes no file. The lock (below), the fetch (`crates/codebase-fetch`, `docs/fetch.md`) and the commands (`docs/cli.md`) are built on it.

The JSON Schema is `schema/codebase-tool-manifest-1.json`, generated from the Rust types and kept in step by a test. The schema checks the shape; the rules below (licence, URLs, paths, placeholders, duplicate platforms) are checked by `codebase_tools::parse`, which reports every problem of a manifest in one run.

All made-up tools of the fixtures are called `acme-*`. A real manifest is written from the vendor's own release page, never from memory.

## The manifests of Codebase

`registry/tools/` holds the real manifests Codebase ships, each written from its vendor's primary sources: today `node.toml` (Node.js, with npm and npx, from nodejs.org, MIS-0029), `bun.toml` (MIS-0032), `oxfmt.toml` (oxfmt, from the GitHub release of oxc-project/oxc) and `prettier.toml` (Prettier, from the npm registry), both of MIS-0101. `registry/tools/README.md` says, for each one, the sources read and their date, the asset of each platform and its line in the checksum file, where the binaries are in the real archives, and what is not verified. A repository copies the file into its own `tools/` and pins a version with `codebase tool add`; how a repository gets a manifest otherwise is not decided yet.

Each manifest is checked twice: offline, by `crates/codebase/tests/registry.rs` (every file parses; the URL, archive and `bin_path` of each platform at one version against a table written by hand in `tests/expect/registry/`; the checksum file of that version, kept in `tests/fixtures/registry/`, read by `codebase-fetch`), and from the real downloads by `crates/codebase/tests/node_real.rs`, `bun_real.rs`, `oxfmt_real.rs` and `prettier_real.rs`, which run only with `CODEBASE_NETWORK_TESTS=1`: the CI workflow `tools-real` runs them on Linux, macOS and Windows on the pushes to `main` and on the pull requests that change `registry/`, `crates/codebase-fetch/`, `crates/codebase-store/` or one of the tests.

Two things the format cannot say yet, met by `oxfmt.toml` and `prettier.toml` (MIS-0101) and worked around, not fixed: a binary is found on the PATH under the name it has in the archive (`oxfmt-x86_64-unknown-linux-gnu`, `prettier.cjs`), never under the name of the tool, so the engine of the `ts` layer searches the PATH for it; and a script cannot be run with its interpreter in front of it, so Prettier has no Windows artifact. Neither release publishes a checksum file, so their manifests have no `[verify]` and their lock entries are `verified = ["tofu"]`.

## The format

```toml
schema = 1                       # must be 1
name = "acme-scan"               # a folder name: letters, digits, . _ -
homepage = "https://acme-scan.example/"
licence = "MIT"                  # SPDX; no GPL, AGPL or LGPL
bins = ["acme-scan"]             # relative, `/`-separated

[versions]                       # how versions are listed, never resolved here
source = "github-releases"       # or "json-index" (url, path) or "git-tags" (url, optional tag)
repo = "acme/acme-scan"
tag = "v{version}"

[[artifact]]                     # one or more
platforms = ["darwin-arm64", "linux-x64"]
url = "https://downloads.acme.example/v{version}/acme-scan_{version}_{os}_{arch}.tar.gz"
archive = "tar.gz"               # tar.gz, tar.xz, zip, none
bin_path = "acme-scan"           # where the binary is in the download
os = { darwin = "macos" }        # optional: the word of {os}, {arch}, {libc}
arch = { arm64 = "aarch64", x64 = "x86_64" }

[verify]                         # optional
checksums = { url = "https://downloads.acme.example/v{version}/checksums.txt", format = "sha256sum" }
provenance = { kind = "github-attestation", repo = "acme/acme-scan" }
```

An unknown key, at any level, is an error. Every URL (`versions`, artifacts, `verify`) is `https://`: a test that needs a local server builds the model in code, where nothing is checked.

`[verify]` is parsed and checked, and nothing is verified by this crate. A `provenance` has a `kind`: `github-attestation` (with `repo`, and optionally `signer_workflow`), `sigstore`, `minisign` or `pgp-checksums`. Only the first has keys in schema 1; the keys of the other three come with the mission that verifies them.

## Platforms

`darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl`, `windows-x64`, `windows-arm64`, and `linux-x64` and `linux-arm64` for "either libc". A platform listed in two `[[artifact]]` tables is an error. A platform nobody lists has no artifact: `Manifest::artifact` returns `None` and the caller says so.

When `linux-x64` is asked, the artifact listed for `linux-x64` is used, else the one for `linux-x64-gnu`, else `linux-x64-musl` (the same for `arm64`). When `linux-x64-gnu` or `-musl` is asked and only `linux-x64` is listed, that one serves both. An exact listing always wins.

## Placeholders

`{version}`, `{os}`, `{arch}`, `{libc}` and `{ext}`, in `url` and `bin_path`; `{version}` alone in `versions.tag` and the `verify` URLs; none in `versions.url`. No expression, no condition.

`{os}` (`darwin`, `linux`, `windows`), `{arch}` (`arm64`, `x64`) and `{libc}` (`gnu`, `musl`) are looked up in the mapping tables of the artifact, and the platform's own word is used when the table has no entry. `{ext}` is the extension of the archive (`tar.gz`, `tar.xz`, `zip`). A placeholder without a value for a platform is an error that names the key: `{libc}` on a macOS, Windows or "either libc" platform, `{ext}` when `archive = "none"`.

## Paths

`bin_path` and every `bins` entry are relative, `/`-separated, with no `..`, no drive letter and no empty part. On a `windows-*` platform the file name of `bin_path` has an extension, written out (`acme-scan.exe`).

## Versions

A version is exact. `tag` is a template of `{version}`; a range in it (`v^{version}`, `>=1`) is an error. `tag` is required for `github-releases` and optional for `git-tags`. It holds `{version}` exactly once, for both sources, since the version is read back from each tag through it (`bun-v{version}`; no `{version}`, or two, is an invalid value). A `github-releases` tag with two (`v{version}-{version}`) was accepted before MIS-0036 and never resolved `latest`: the release's tag never matched it. The version given to `Manifest::artifact` starts with a letter or a digit and has only letters, digits, `.`, `+`, `_` and `-`.

### Which version is `latest`

`codebase tool add <name>@latest` and `codebase tool outdated` (`docs/cli.md`) ask the source of `[versions]` for its versions (the entries of a `json-index`, the tags of a `git-tags` repository listed by `git ls-remote --tags --refs`) and take the latest by one rule, the same for every source (`codebase_store::newest_release`, MIS-0031):

- Without a `tag` template (a `json-index`, a `git-tags` source without `tag`), a leading `v` of what the source wrote is removed (`v24.22.3` is `24.22.3`); nothing else is rewritten. A `git-tags` source without `tag` takes its tags whole (`v1.2.3` is a version, `bun-v1.2.3` is not).
- With a `tag` template, the version is what `{version}` matched in the name, as it is: no `v` is removed after the template, which already says where the version starts, and a name the template does not make is not a candidate. With `tag = "bun-v{version}"` only the tags it makes are candidates (`bun-v1.2.3` is `1.2.3`; `v0.1.1` and `canary` are passed over; `bun-vv9.9.9` is not a candidate, since `v9.9.9` is not a version). Bun needs it: its repository also holds an old `v0.1.1` (MIS-0032). Before MIS-0034 a `v` was removed after the template too.
- A candidate is a version that is exact by the rule of the lock (`docs/cli.md`: a digit first, no range, no wildcard, no alias, no empty part between dots), whose core is three numbers `X.Y.Z` (no leading zero), and that has no pre-release part: no `-` after the core numbers, in build metadata included. Build metadata (`+...`) is allowed when it is semantic versioning's: dot-separated identifiers, none empty, each of `[0-9A-Za-z-]` (`1.0.0+build.7` is a candidate). A version with other build metadata (`2.0.0+a+b`, `2.0.0+a_b`) is not a candidate, and is passed over like a pre-release (MIS-0036). This narrows `latest` only: the lock's rule of exact versions and an explicit pin are unchanged, so a pin `2.0.0+a+b` still passes the rule of the lock.
- The highest core by semantic-version precedence wins (numbers compared as numbers: `2.10.0` is above `2.9.1`). A number has no upper bound: one above `u64::MAX` (`99999999999999999999.0.0`) is compared by its value like any other (a longer number is larger, leading zeros being refused), never dropped (MIS-0034). Build metadata is ignored for the order, and a version that has it is not chosen when the same core without it is listed; between equal cores that all have it, the first by byte order is chosen, so the order of the source never decides.
- A source with no candidate (empty, pre-releases only) is an error that names the source (its code is in `docs/store.md`), never a silent "same as the pin".

`latest` is the newest release, not the newest LTS of a runtime: "the newest LTS" (Node's `lts` field) is another question, not answered by this version. GitHub releases keep their own answer: the release the API calls latest, with drafts and prereleases refused (`docs/cli.md`). The build-metadata rule above applies to it too, through the same function (`is_semver_build`): there is no other release to fall back on, so a latest release whose version, read through the template, has build metadata that is not semantic versioning's (`v2.0.0+a+b`) is refused the way a prerelease is, and a kept answer with such a tag is not used (MIS-0038). `v1.0.0+build.7` is still `1.0.0+build.7`.

A `git-tags` source is listed by `git -c http.lowSpeedLimit=1 -c http.lowSpeedTime=60 ls-remote --tags --refs -- <url>`: a transfer that stays below one byte per second for 60 seconds (`codebase_vcs::LS_REMOTE_LOW_SPEED_SECONDS`) is ended by `git`, and the command fails as for a repository that cannot be reached (exit 4; its code is in `docs/cli.md`). It is git's own limit on a slow transfer, not an overall deadline, and only for HTTP; the variables `GIT_HTTP_LOW_SPEED_LIMIT` and `GIT_HTTP_LOW_SPEED_TIME`, when set, take precedence over it as git documents (MIS-0034).

A `json-index` source is a JSON document at `url`, fetched within `codebase_store::MAX_INDEX_BYTES` (8 MiB; an index over it is an error naming the constant), that must be an array of objects (else an error, `docs/store.md`). The version of an entry is the string under its key `path`; `path` is a top-level key name, looked up as written (a dotted path such as `a.b` is not followed into nested objects). An entry without the key, or whose value is not a string, is skipped, and `tool add` says how many were. An index that starts with a byte-order mark (`EF BB BF`) is not JSON to the reader and is refused like any other document that is not JSON, with the error of an index that cannot be read (`codebase_store::codes::RELEASE_UNREADABLE`, whose number `docs/store.md` gives: this file names only the codes of `codebase-tools`); the mark is not removed.

## Licence

`licence` is an SPDX expression and is required. A GPL, AGPL or LGPL identifier (any version, with or without `+`) is refused: the manifests of this registry accept no tool whose own licence is GPL, AGPL or LGPL. This is a choice of the registry's manifests, distinct from the rule on the dependencies built into Codebase below (the owner's delegated decision of 2026-12-03, MIS-0038). In `A OR B` one acceptable side is enough (`Apache-2.0 OR GPL-3.0-only` is accepted); in `A AND B` every side must be acceptable.

The rule "no GPL, AGPL or LGPL" of `AGENTS.md` covers the dependencies built into Codebase, not the tools a repository downloads and runs: for a tool, `licence` names the tool's own licence, and the libraries its binary links are not read (Bun is MIT and its binary links LGPL libraries, `registry/tools/README.md`; the owner's delegated decision of 2026-12-01, MIS-0036).

## The lock

`codebase.lock` holds the tools of a repository after its `[[layer]]` entries and before its `[files.*]` tables, as `design/05` section 5 says. It is the trust anchor: an install verifies the download against it, always, and `codebase check` says what is wrong with it. This crate reads and writes the entries and checks them; it downloads nothing (`codebase-fetch` does, and makes an entry from a download: `docs/fetch.md`) and writes no entry into the lock: `codebase tool add` does (`docs/cli.md`). The JSON Schema of the whole lock is `schema/codebase-lock-1.json`, kept in step with the reader by tests. The version of the lock stays `version = 1`: a lock without tools is read and written byte for byte as before.

```toml
[[tool]]
name = "acme-scan"
version = "1.4.2"                # exact, never a range or an alias
manifest = "sha256:<64 hex>"     # the SHA-256 of the bytes of the manifest as read

[tool.platform.darwin-arm64]
url = "https://downloads.acme.example/scan/v1.4.2/acme-scan_1.4.2_macos_aarch64.tar.gz"
sha256 = "<64 lowercase hex digits, no prefix>"
verified = ["attestation:github:acme/acme-scan", "checksums:sha256sum"]
```

Tools are written in the order of their names, the platforms of a tool in the order of the platform list above, every block separated by one empty line, with LF line ends, no timestamp and no absolute path. Reading a valid lock and writing it again gives the same bytes. An unknown key under `[[tool]]` or `[tool.platform.<id>]` is an error, and so is a missing key or a value of the wrong type.

A `verified` value is `tofu` (trust on first use: nothing signed the release, so the first download was trusted), or `<kind>:<detail>` where `kind` is `checksums`, `attestation`, `sigstore`, `minisign` or `pgp`. The detail is free text without spaces and may hold `:` (`checksums:pgp:acme-release-keys`). An empty `verified` is an error. Nothing here verifies a method: the value says how the entry was verified when it was made.

### What `codebase check` says about the tools

Only a repository with a `[toolchain.tools]` table or a `[[tool]]` entry is looked at. A tool entry is only compared with a manifest when the repository holds it as `tools/<name>.toml`; without the file, the checks that need a manifest are not run for that tool.

- The entries themselves: a platform id this list does not know, a `sha256` or `manifest` that is not a hash, a URL that is not `https://`, a tool listed twice, a version that is not exact, an empty or ill-formed `verified`.
- With the manifest: the `manifest` hash differs from the hash of the manifest (it changed since the entry was made), a platform that the manifest lists and the lock lacks while `[toolchain] platforms` names it (default: `darwin-arm64`, `darwin-x64`, `linux-x64-gnu`, `linux-arm64-gnu`, `windows-x64`), and a locked URL that is not the one `Manifest::artifact` gives for the platform and version.
- With the contract: a tool of `[toolchain.tools]` that has no entry at its version, and an entry of a tool the contract no longer lists. A tool that the contract installs from another `source`, or reads `from` a native file, has no entry in the lock.
- Every entry that is `verified = ["tofu"]` is an `info` finding, and an `error` when `[policy.tools] allow_tofu = false` is set by a layer or by the repository.

The two keys of the contract behind this: `[toolchain] platforms`, a list of platform ids (an unknown id, a repeated id and an empty list are contract errors; the lists of two layers are joined without repeats), and `[policy.tools] allow_tofu`, a boolean that is `true` unless set. The strictest value wins across layers and the repository: once a layer says `false`, nothing below it can say `true`. The findings are those of one rule, `tool-lock`; a waiver does not apply to them.

`codebase update` moves the layers and leaves the `[[tool]]` entries as they were: the lock it writes, at the end of an update or at `--continue`, holds the same entries byte for byte, and `--abort` puts the lock back as it was. `codebase lock` keeps the entries of the lock it rewrites too.

`codebase_tools::frozen` is the check behind `codebase install --frozen`: every tool of the contract has an entry for the platform at the contract's version, and what is missing is listed, tool and platform by name. A lock made on macOS passes for `linux-x64-gnu` when that platform is in it.

## Error codes

Each error has a code, what, why, fix, a docs link and a location: the manifest, the key path and, when the problem has a place in the text, the line.

- CBK-0427: the licence is a GPL, AGPL or LGPL one. Use a tool under another licence.
- CBK-0428: a URL is not `https://` (`http://`, `file://`). Use an `https://` URL.
- CBK-0429: the manifest is not valid TOML. Fix the syntax at the line shown.
- CBK-0430: a key the schema does not know. Remove it or fix the typo.
- CBK-0431: a required key is missing (`licence`, `versions`, `artifact`, ...). Add it.
- CBK-0432: a value of the wrong type. Write it with the type the message names.
- CBK-0433: `schema` is missing, not an integer, or not `1`. Write `schema = 1`.
- CBK-0434: a value of the right type that is not acceptable: an empty list, a name that is not a plain folder name, an unknown `source`, `archive`, `format` or `kind`, a licence that is not an SPDX expression, a version that is not a plain version.
- CBK-0435: a platform id that does not exist. Use one of the ten listed above.
- CBK-0436: a platform listed in two places. Remove one.
- CBK-0437: a placeholder that is unknown, unclosed, not allowed in this key, or without a value for a platform.
- CBK-0438: a path that is empty, absolute, has a drive letter, a backslash, `..` or an empty part.
- CBK-0439: a Windows `bin_path` without an extension. Write the `.exe`.
- CBK-0440: a tag that reads as a range of versions. Name the tag of one version, with `{version}`.
- CBK-0441: the `[[tool]]` entries of `codebase.lock` cannot be read: invalid TOML, an unknown or missing key, a value of the wrong type. Restore the lock from git, or write the entry again.
- CBK-0442: a platform id of the lock that does not exist. Use one of the ten listed above.
- CBK-0443: a `sha256` that is not 64 lowercase hex digits, or a `manifest` that is not `sha256:` and 64 lowercase hex digits.
- CBK-0444: a URL of the lock that is not `https://`.
- CBK-0445: a tool listed twice in the lock. Keep one entry.
- CBK-0446: a locked version that is not exact: a range, a wildcard or an alias such as `latest` or `lts`. Aliases are resolved when the entry is made, never stored.
- CBK-0447: a `verified` that is empty. Write `["tofu"]` for trust on first use.
- CBK-0448: a `verified` value that is not `tofu` or `<kind>:<detail>` with a known kind.
- CBK-0449: the manifest changed since the entry was made: its hash is not the one the lock recorded. Review the manifest, then lock the tool again.
- CBK-0450: a platform that the manifest lists and the lock lacks, while the contract names it. Lock the tool again on that platform.
- CBK-0451: a locked URL that is not the one the manifest gives for the version and the platform, or a platform the manifest has no artifact for.
- CBK-0452: an entry verified by trust on first use only. An `info`, and an `error` when `allow_tofu = false`.
- CBK-0453: a tool of `[toolchain.tools]` that the lock has no entry for at the contract's version. Run `codebase tool add`.
- CBK-0454: an entry of a tool that `[toolchain.tools]` no longer lists. Run `codebase tool add` to lock the tools of the contract, or remove the entry.
- CBK-0455: `--frozen` found the lock without a tool or a platform that the contract needs.
