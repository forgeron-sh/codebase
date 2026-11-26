# Tool manifests

A tool manifest describes a tool as data: where its versions are listed, which file each platform downloads, where the binary is inside it, and how the download is checked. The format is `design/05` section 3 (DEC-0019); `crates/codebase-tools` reads it, checks it and says which artifact a platform downloads. It reads no network and writes no file. The lock (MIS-0019), the fetch (MIS-0020) and the commands (MIS-0022) are built on it.

The JSON Schema is `schema/codebase-tool-manifest-1.json`, generated from the Rust types and kept in step by a test. The schema checks the shape; the rules below (licence, URLs, paths, placeholders, duplicate platforms) are checked by `codebase_tools::parse`, which reports every problem of a manifest in one run.

All made-up tools of the fixtures are called `acme-*`. A real manifest is written from the vendor's own release page, never from memory.

## The format

```toml
schema = 1                       # must be 1
name = "acme-scan"               # a folder name: letters, digits, . _ -
homepage = "https://acme-scan.example/"
licence = "MIT"                  # SPDX; no GPL, AGPL or LGPL
bins = ["acme-scan"]             # relative, `/`-separated

[versions]                       # how versions are listed, never resolved here
source = "github-releases"       # or "json-index" (url, path) or "git-tags" (url)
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

A version is exact. `tag` is a template of `{version}`; a range in it (`v^{version}`, `>=1`) is an error. The version given to `Manifest::artifact` starts with a letter or a digit and has only letters, digits, `.`, `+`, `_` and `-`.

## Licence

`licence` is an SPDX expression and is required. A GPL, AGPL or LGPL identifier (any version, with or without `+`) is refused, as no such dependency is accepted in this repository. In `A OR B` one acceptable side is enough (`Apache-2.0 OR GPL-3.0-only` is accepted); in `A AND B` every side must be acceptable.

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
