# The commands of the tools

`codebase tool add`, `codebase tool outdated` and `codebase setup` (alias `codebase install`) put the pieces of `docs/tools.md` (manifests and the lock), `docs/fetch.md` (download and verify) and `docs/store.md` (the store) together: a repository pins a tool, and a clone installs exactly it (`design/05` sections 4, 5 and 8). They run at the root of the repository, where `codebase.toml` is, and read the manifest of a tool from `tools/<name>.toml`.

Each error has a code, what, why, fix and a docs link (DEC-0039); the codes are those of `docs/tools.md`, `docs/fetch.md` and `docs/store.md`. The exit codes are those of `codebase check`:

| Exit | Meaning |
| --- | --- |
| 0 | done, or nothing to do |
| 1 | refused, or a download, a checksum or a verification failed |
| 2 | `codebase.toml` or `codebase.lock` is invalid or cannot be read |
| 4 | the environment: the network, the tool store, the platform of the machine |

`tool outdated` adds 10, as `codebase check-update` does.

## `codebase tool add <name>@<version>`

Pins the exact version in `[toolchain.tools]` of `codebase.toml` and writes the `[[tool]]` entry of `codebase.lock` for every platform of `[toolchain] platforms` (default: the five of `docs/tools.md`) that the manifest lists.

- The version is exact (the test of the lock: a digit first, no range, no wildcard, no alias), or `latest` when the manifest's `[versions] source` is `github-releases`. Any other alias or range (`lts`, `^1.2`), and `latest` for `json-index` or `git-tags`, is refused before any network access (CBK-0500).
- `latest` is the release that `<api>/repos/<owner>/<name>/releases/latest` names, read for `tag_name`, `prerelease` and `draft` only; a draft or a prerelease is refused (CBK-0502), and the version is what the manifest's `tag` (`v{version}`) leaves of the tag. The base URL `<api>` is `--github-api`, else `CODEBASE_GITHUB_API`, else `https://api.github.com`. The request is anonymous: no token is read or sent, and a rate limit (`403`, `429`) is an error that says so (CBK-0503).
- For each platform the manifest lists, the artifact is downloaded, hashed and, when the manifest has `[verify].checksums`, checked against the checksum file (`create_entry`, `docs/fetch.md`), in a temporary name of `tools/.downloads/` of the store that is removed at the end. The platforms the manifest does not list are named in the output, and get no entry (a musl platform, for example, `design/05` section 9). A manifest that lists none of the contract's platforms is refused (CBK-0473).
- Nothing is written until every download and check has passed: a failing checksum, an unreachable server or a refused version leaves both files as they were, and the command says so.
- A tool without a checksum file gets entries trusted on first use (`verified = ["tofu"]`), which the output says; it is refused before any download when `[policy.tools] allow_tofu = false` (CBK-0452).
- `codebase.toml` is edited in place: one key changes, its comments, order and layout stay. A tool already pinned as a table `[toolchain.tools.<name>]` gets its `version` changed. A tool read `from` a native file or installed by a `source` or a `manager`, an inline `[toolchain]` table, or a name with a `.` is refused with nothing written (CBK-0506).
- A tool already pinned at that version, whose entry was made from the same manifest and has every platform, is left as it is, and the command says so. At another version, the pin and the entry are replaced. At the same version with a platform missing (one added to `[toolchain] platforms`), the entries already there are kept and only the missing ones are made.
- A lock that cannot be read is an error (exit 2), never rewritten.
