# The tool store

`crates/codebase-store` installs a tool that the lock describes into the store of the machine and says where its binaries are (`design/05` section 7). It builds on `codebase-fetch` (download, verify, extract: `docs/fetch.md`) and `codebase-tools` (manifests and the lock: `docs/tools.md`). It adds no command, runs no process and reads no repository: the commands are in `crates/codebase` (`docs/cli.md`), and `codebase exec`, the PATH and the toolchain identity in `docs/exec.md`. It also says which version is the latest release of a tool, for those commands.

## Layout

```text
$CODEBASE_HOME
  tools/
    <name>/<version>/<platform>/     an installed tree, read-only, with its marker
    <name>/<version>/.tmp-*          an extraction in progress, or a tree set aside
    .downloads/<sha256>              verified archives, kept for offline installs
    .downloads/tmp-*                 a download in progress
    .locks/<name>.lock               the per-tool lock
    .locks/.downloads.lock           shared by every install, exclusive to `gc_downloads`
  cache/
    releases/<sha256>                the latest release of a repository, kept 24 hours
  cache/                           the task cache (on by default): cas/, ac/, last/, tmp/ and .locks/store.lock (`docs/cache.md`)
```

The home is `~/.local/share/codebase` (`%LOCALAPPDATA%\codebase` on Windows), moved by `CODEBASE_HOME`, and by an argument of the command over both. `home_from_env(argument)` is the one function that reads them, and `offline_from_env()` the one that reads `CODEBASE_OFFLINE`; everything else takes the home and the options as values. A home that is not an absolute path is refused (CBK-0493), by `home_from_env` and by every function given one (`install`, `locate`, `clean_temporary`, `gc_downloads`) before it reads or writes anything: a relative one would move with the current directory. `XDG_DATA_HOME` is not read.

A tree is complete when it is a directory whose marker, `.codebase-installed`, is a regular file holding the SHA-256 of the archive it was extracted from, and whose binary (the `bin_path` of the manifest for the platform) is a regular file reached from the tree without following a link: each component a directory, none a link. A tree without the marker, or whose marker names another archive than the lock entry, is incomplete and is replaced by the next install.

## The API

```rust
let home = home_from_env(None)?;
let options = Options { offline: offline_from_env(), ..Options::default() };
let installed = install(&home, &locked_platform, &manifest, "1.4.2", Platform::LinuxX64Gnu, &HttpTransport::new(), &options)?;
let bins = locate(&home, "acme-scan", "1.4.2", Platform::LinuxX64Gnu, &manifest)?;
let removed = clean_temporary(&home, &options)?;
let keep: Vec<Sha256> = locked_hashes.iter().filter_map(|sha| Sha256::parse(sha)).collect();
let collected = gc_downloads(&home, &keep)?;
```

`Options` holds `offline`, the `Limits` of `codebase-fetch`, `stale_after` (default 1 hour) and `lock_wait` (default 10 minutes). Its hidden `test_hook` is called at three stages of an install (after the download, after the extraction, before the final rename) so that the tests can hold the lock there or exit as a crash would; it is `None` in every production path.

## The latest release

`latest_release(home, api, repo, tag, transport, options)` asks `<api>/repos/<repo>/releases/latest` (`api` from `github_api_from_env`: the argument, else `CODEBASE_GITHUB_API`, else `https://api.github.com`) and reads three fields of the answer: `tag_name`, `prerelease` and `draft`. A draft or a prerelease is refused, and the version is what the manifest's `tag` (`v{version}`) leaves of the tag, when it is an exact version. A version whose build metadata (`+...`) is not semantic versioning's (`v2.0.0+a+b`) is refused as a prerelease is (CBK-0502, naming the repository and the tag): the rule of `docs/tools.md`, the one function `is_semver_build` that `newest_release` also applies (MIS-0038). The answer is downloaded by `codebase-fetch` into a temporary name of `tools/.downloads/`, at most `max_checksums_bytes`, with no token and no credential, and removed. A `404` is CBK-0502, a `403` or `429` CBK-0503.

`latest_release_cached(..., max_age)` keeps the tag of the answer in `cache/releases/<sha256 of the base URL and the repository>` (the time and the tag, two lines, written under a temporary name and renamed) and uses it while it is younger than `max_age` (`RELEASE_CACHE_AGE`, 24 hours, `design/05` section 4). A kept answer that cannot be read or is dated in the future, or whose tag `latest_release` would refuse for its build metadata, is asked for again; one that cannot be kept is not an error. `codebase tool outdated` uses it; `codebase tool add` asks every time.

`newest_release(names, template)` is the one rule of `docs/tools.md` for every other source: the highest `X.Y.Z` without a pre-release part among what the source wrote, its leading `v` removed, build metadata losing to the same version without it. It returns a `Release` whose `tag` is the name as written and whose `version` is the version.

`latest_in_index(home, url, path, transport, options)` fetches the index of a `json-index` source the way `latest_release` fetches its answer (a temporary name of `tools/.downloads/`, removed), within `MAX_INDEX_BYTES` (8 MiB, a constant: an index over it is CBK-0463 naming it), reads it as a JSON array of objects (else CBK-0501), entry by entry, keeping only the string under the top-level key `path` of each (no tree of the whole document is built: an index of 8 MiB is read in memory of the order of its size, MIS-0034) (an entry without it, or with another kind of value, is skipped and counted in `IndexAnswer::skipped`) and returns the newest release (none: CBK-0502). `latest_in_index_cached(..., max_age)` keeps the name of the answer in `cache/releases/<sha256 of "json-index", the URL and the path>`, in the format and for the time of `latest_release_cached`.

`latest_in_tags(url, template, options, list)` is the newest release among the tag names `list` gives (the caller runs `git ls-remote --tags --refs` through `codebase-vcs`, which the store does not depend on), read through `template` when there is one (`bun-v{version}`: a tag the template does not make is passed over, and the version is what `{version}` matched, with no `v` removed after the template). Offline, `list` is not called and the error is CBK-0457. No release among the tags is CBK-0502 naming the repository; an error of `list` is returned as it is (`codebase` gives CBK-0460 for a repository that cannot be reached). `latest_in_tags_cached` keeps the tag in `cache/releases/<sha256 of "git-tags" and the URL>`, read again through the template of the day, as the other two are kept.

## Install

`install(home, entry, manifest, version, platform, transport, options)`, where `entry` is the lock entry of `platform`:

1. The name of the manifest, the version and the entry are checked: each becomes a folder of the store, so a name or a version that is not plain, a `bin_path` that is not a path inside the tree (empty, absolute, a `.` or `..` component, an empty component, a backslash, a drive or colon, a NUL), an entry of another platform or a `sha256` that is not 64 lowercase hex digits is refused before anything is written (CBK-0498, or the code `codebase-tools` gives a version).
2. The lock of the kept downloads is taken shared, then the per-tool lock `tools/.locks/<name>.lock` (below).
3. If `tools/<name>/<version>/<platform>/` is complete for the entry's SHA-256 and the manifest's `bin_path`, it is returned as it is: no network access, nothing read from the downloads.
4. Otherwise the archive is `tools/.downloads/<sha256>`, verified again against the entry (the hash is computed, always), or, when not offline, it is downloaded into `tools/.downloads/tmp-*`, verified against the lock with `verify_against_lock`, put on disk and renamed to `tools/.downloads/<sha256>`. Online, a kept archive that does not match its name is removed and downloaded again; offline, it is an error (the CBK-0469 of `codebase-fetch`). Offline, an archive that is not kept is an error naming the tool, the platform and the hash, and saying to run `codebase install` once with the network (CBK-0496).
5. The archive is extracted into `tools/<name>/<version>/.tmp-*` by `codebase-fetch`'s `extract`, with every rule of `docs/fetch.md`. An archive that holds `.codebase-installed` at its root is refused (CBK-0499). The `bin_path` of the platform's artifact must be a regular file of the tree (the CBK-0488 of `codebase-fetch`).
6. The marker is written last and put on disk, the tree is renamed to `<platform>`, and then it is made read-only (no write bit on Unix, files and directories; the read-only attribute of the files on Windows; links are left as they are). The rename comes first because macOS renames a directory only when it may write it (its `..` entry changes); Linux does not ask. A tree already under that name (incomplete, or from another archive) is first given back the write permission of its top directory, renamed to a `.tmp-*` name, then made writable throughout and removed.

A crash between the rename and the change of mode leaves a complete tree that is still writable, in whole or in part. It is complete all the same: completeness is the marker and the binary, never the mode, and the next install returns it as it is, without making it read-only. Every removal of a tree (a tree replaced, a stale temporary name, a failed extraction) gives the write permission back first, whatever the mode it has.

A failure removes what it made. A crash, or a failure whose cleanup fails, leaves only temporary names: never a directory under its final name without its marker, and never a file under `tools/.downloads/<sha256>` that was not verified.

`Installed` says where the tree is, the binaries, and how it was got: `AlreadyInstalled`, `FromDownloads` or `Downloaded`.

## The per-tool lock

Two processes installing the same tool, from two worktrees for example, coordinate through `tools/.locks/<name>.lock`, locked with the file locking of the operating system (`File::try_lock` of `std`). The second one waits, polling, then finds the tree complete and reuses it: the archive is downloaded once. A wait longer than `lock_wait` is an error naming the lock file (CBK-0495). A process that dies, killed or crashed, releases its lock with it, so it never blocks the next install. The lock files are never removed.

Every install also holds `tools/.locks/.downloads.lock` shared, from before its per-tool lock to its end, and `gc_downloads` takes it exclusive without waiting: an install that runs makes `gc_downloads` remove nothing and fail with CBK-0495, and an install that starts while `gc_downloads` runs waits for it, at most `lock_wait`. So no kept archive is removed between its check and its extraction.

The lock is per tool name, for every version and platform of it. Installs of two different tools do not wait for each other; two tools whose archives have the same SHA-256 share the kept download.

## Locate

`locate(home, name, version, platform, manifest)` returns the absolute path of the `bin_path` of the platform's artifact in the installed tree. It only reads: a `bin_path` that is not a path inside the tree is refused (CBK-0498), and a tree without its marker, or whose binary is missing, is not a regular file or is reached through a link, is not installed (CBK-0497). The entries of the manifest's `bins` are names of the tool's executables, not paths in the archive, and are not resolved here.

`installed_archive(home, name, version, platform)` returns the SHA-256 the marker of the tree holds, or `None` when there is no tree with a marker; it only reads, and says nothing of the binary. `codebase exec` and `codebase doctor` compare it with the lock entry (`docs/exec.md`).

`identity(tools, native, home, platform)` makes the toolchain identity of `docs/exec.md` from the markers of the tools and the bytes of the native files the caller read. It reads the store only, and runs nothing.

## Temporary names and kept downloads

`clean_temporary(home, options)` removes the temporary names (`tools/.downloads/tmp-*` and `tools/<name>/<version>/.tmp-*`) older than `stale_after`, and returns them, relative to the home. The age of a name is that of the newest change of the name itself and of the entries directly in it, so a download being written (its `.part` file changes, not its directory) is young. A tree of a tool whose lock another process holds is not looked at. `install` does the same for the temporary names of its own tool, under its lock, and for the downloads. What this does not cover is in the known limits.

`gc_downloads(home, keep)` removes the archives of `tools/.downloads` whose SHA-256 is not in `keep`, and returns them. A temporary name, or any name that is not a SHA-256, is never removed. It holds `tools/.locks/.downloads.lock` exclusive while it runs, or removes nothing when an install holds it (above). Nothing calls it yet; the policy of what to keep comes with the commands.

## Writes of the lock and the contract

`codebase.lock` and `codebase.toml` are not in the store, but they are written the way it writes its own files: `codebase_template::write_atomic(path, bytes)` writes `<name>.tmp-<pid>-<n>` in the directory of the file, syncs it, and renames it onto the file; when anything fails the temporary file is removed and the file is as it was. The bytes are exactly the bytes given: no change of line endings, no newline added. The temporary file has the permissions of the file it replaces from its creation, before any byte is written, so it is never readable by more users than the file; a temporary name already taken (a leftover of a crashed run with the same pid, as in a container where `codebase` is pid 1) is skipped for the next number, up to 1000 tries, and never removed or overwritten. The new file keeps the permissions of the one it replaces, and a read-only file is refused, as a plain write refuses it, rather than replaced by the rename. `stage` and `Staged::commit` are its two halves, for a command that writes two files (`docs/cli.md`). The directory is not synced after the rename (`std` cannot on Windows), and two processes writing at once are not kept apart. A temporary file a crash left is never read, and can be deleted.

What was measured, and where: on Linux, the tests of `crates/codebase-template/tests/atomic_write.rs` (the bytes, the replacement of an existing file, a target that is a directory, a missing or read-only directory, a read-only file, the mode kept, no temporary name left). CI runs the same tests on macOS and Windows, where `std::fs::rename` replaces an existing file, as its documentation says; the test of the replacement is what checks it there. A rename onto a file that another process holds open can fail on Windows, and the write then fails with the file as it was. Not measured: what a power loss or a kill in the middle of the rename leaves, on any system, and whether a reader on Windows can see the target missing during the rename.

## Diagnostics

A path in an error is relative to the home (`tools/.locks/acme-scan.lock`), or named by the tool, the version and the platform; the home itself never appears, also in the errors of `codebase-fetch` that the store passes on, which keep their own code.

## Error codes

Each error has a code, what, why, fix, a docs link and a location. The codes are `CBK-0493` to `CBK-0506`; those from `CBK-0500` are given by the commands of the tools (`docs/cli.md`), by `latest_release`, `latest_in_index` and `latest_in_tags`.

- CBK-0493: the home of the store cannot be found (neither `CODEBASE_HOME` nor the base of the default home is set), or is not an absolute path. Set `CODEBASE_HOME` to an absolute path.
- CBK-0494: a file or directory of the store could not be created, read, written, renamed, removed or locked. Check the permissions and the free space of the home.
- CBK-0495: another install of the same tool held its lock, or `gc_downloads` the lock of the kept downloads, for longer than `lock_wait`; or `gc_downloads` found an install running and removed nothing. The error names the lock file. Wait for the other process, or raise the wait.
- CBK-0496: offline, and the archive of the tool is not in `tools/.downloads`. The error names the tool, the platform and the SHA-256. Run `codebase install` once with the network.
- CBK-0497: the tool is not installed for the platform, or its tree is incomplete. Run `codebase install`.
- CBK-0498: a tool name, a version or a lock entry that cannot name a place in the store: a name that is not plain (also a name Windows reserves, `con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9` in any case and with any extension, or a name ending in `.`, refused on every system), a `bin_path` that is not a path inside the tree, the entry of another platform, a `sha256` that is not 64 lowercase hex digits, a name that is not the manifest's.
- CBK-0499: the archive holds `.codebase-installed` at its root, the name of the marker of a complete install. It cannot be installed into the store.
- CBK-0500: a version that is not exact and that this version does not resolve: an alias such as `lts` or a range such as `^1.2`. Pin an exact version, or ask for `latest`, which is resolved for every source of versions.
- CBK-0501: the answer of the releases API cannot be read (not JSON, or without a string `tag_name`, a boolean `prerelease` or a boolean `draft`), the repository is not `owner/name`, or the tag of the release is not one the `tag` of the manifest makes (`v{version}`) with an exact version; or the index of a `json-index` source is not JSON (one that starts with a byte-order mark included: the mark is not removed), not an array, or has an entry that is not an object. Check `versions` in the manifest, or pin an exact version.
- CBK-0502: the repository has no release that is neither a draft nor a prerelease (the API answered `404`, or named a draft or a prerelease); or the index of a `json-index` source, or the tags of a `git-tags` source, list no version that is a release by the rule of `docs/tools.md` (none, or pre-releases only). The error names the source. Pin an exact version.
- CBK-0503: the releases API refused the request with `403` or `429`: its rate limit of anonymous requests is reached. Wait until it resets, or pin an exact version.
- CBK-0504: this machine is not one of the eight platforms of the tools, so nothing says which artifact it installs. Pass `--platform`.
- CBK-0505: the manifest of a tool is not in `tools/<name>.toml` of the repository, or the name is not a plain name. Write the manifest there.
- CBK-0506: `codebase.toml` cannot take the pin without being rewritten: the tool is read `from` a native file or installed by a `source` or a `manager`, `[toolchain]` or `[toolchain.tools]` is an inline table, or the name has a `.`. Write the pin by hand.

## Known limits

- **Platforms:** the tests run on Linux here; CI runs them on macOS and Windows too. The rename of a directory before it is made read-only (macOS refuses to rename a read-only one), the release of a lock by a killed process and the polling of `try_lock` are what those runs check.
- **Stale age:** a download is young while its `.part` file changes. A download that receives no byte for longer than `stale_after` (the default `idle_timeout` of a download, 120 s, is far below the default hour, but a caller can lower `stale_after`) is stale, and `clean_temporary` or an install of another tool may remove it while the process that writes it is alive; that download then fails, and nothing under a final name is affected. A tree being extracted is protected by its tool's lock, not by its age: the entries deeper than its first level are not looked at.
- **A running binary:** replacing a tree whose binary is running fails on Windows (the file is in use), with CBK-0494.
- **fsync:** `design/05` section 7 says fsync before the rename. What is synced: the kept archive (before its rename to `<sha256>`) and the marker (before the rename of the tree). What is not: the files and directories that `extract` writes, and the directories whose entries the renames change. A power loss right after an install can therefore leave a tree under its final name whose marker is on disk while a file of it is not. Syncing every extracted file costs one call per file, and syncing a directory is not possible with `std` on Windows; both are left for a later mission, with a measure of the cost. A crash of the process (not of the machine) is covered: the data is in the operating system's cache.
