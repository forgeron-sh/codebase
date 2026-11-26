# Fetch: download, verify, extract

`crates/codebase-fetch` puts the bytes of a tool on a developer's disk: it downloads the artifact a manifest names for a platform, checks it against the lock, and extracts it into a directory it is given, refusing every hostile archive (`design/05` section 5, `design/07` section 6). It also makes a lock entry for a platform from a download. It is separate from `codebase-tools` so that the HTTP, TLS and archive libraries stay out of the crates that only read manifests and locks; `deny.toml` lets only this crate use `ureq`, `flate2`, `tar`, `zip` and `lzma-rs`, and only `codebase` use this crate.

What it does not do: install into the store or lock between processes (MIS-0021), write `codebase.lock` or read the repository (MIS-0022), resolve versions, verify a signature or a provenance (NB-0018), send a credential, use a mirror or a custom CA bundle. The tools it is given are made-up ones in the tests (`acme-*`); no real asset name or checksum is stored here.

## The API

```rust
let options = Options::from_env();                 // limits, and CODEBASE_OFFLINE
let transport = HttpTransport::new();              // ureq with rustls; https only
let got = fetch(url, dir, &options, &transport)?;  // streams to dir/<name>, hashes while writing
verify_against_lock(&got.path, "acme-scan", &locked_platform)?;
extract(&got.path, Archive::TarGz, "acme-scan", destination, &options.limits)?;
let made = create_entry(&manifest, "1.4.2", Platform::LinuxX64Gnu, &transport, dir, &options)?;
```

`Transport` is a trait with one request, no redirect followed and no way to give it a credential. The production one is `HttpTransport::new()`; the tests use an in-memory one and `HttpTransport::loopback_http_for_tests()`, which accepts `http://127.0.0.1:<port>` and nothing else. `Options::default()` has no offline flag and does not read the environment; `fetch` reads `CODEBASE_OFFLINE` itself.

## Download

- The URL is checked before any connection, without a URL library: not `https://`, a control character or any white space, a backslash, an empty host, a user name or password (`user@host`, anywhere before the path), or a port that is not a number from 1 to 65535 is refused (NB-0016).
- Redirects are followed by `fetch`, at most 5, and each target (absolute, `//host/x`, `/x` or relative) passes the same checks as the first URL: no downgrade to `http://`, no userinfo. A redirect without a target is refused.
- The body streams to `<dir>/<last segment of the URL>.part` and is renamed when complete, hashing the SHA-256 as it is written. The name is the last segment of the URL that was asked for, with every character that is not a letter, a digit, `.`, `_`, `-` or `+` replaced. A failure removes the partial file: nothing is left in `dir`.
- A body shorter than its `Content-Length` is an error. The size is counted on the bytes that arrive, whatever the server announced.
- The proxy variables `HTTPS_PROXY`, `https_proxy` and `NO_PROXY` are read by `ureq`. `CODEBASE_OFFLINE=1`, or `Options::offline`, refuses any download before it starts.
- No header but the ones HTTP needs is sent. `Authorization` and cookies never are.

| Limit (`Limits`) | Default | Hit |
| --- | --- | --- |
| `max_download_bytes` | 1 GiB | CBK-0463 |
| `connect_timeout` | 30 s | CBK-0462 |
| `idle_timeout` (no byte) | 120 s | CBK-0462 |
| `max_redirects` | 5 | CBK-0459 |
| `max_entries` per archive | 100 000 | CBK-0464 |
| `max_extracted_bytes` per archive | 4 GiB | CBK-0465 |
| `max_path_bytes` | 4096 | CBK-0466 |
| `max_depth` (path components) | 64 | CBK-0467 |
| `max_checksums_bytes` | 1 MiB | CBK-0463 |

A limit that is hit names itself, its value and how to raise it.

## Verify

`verify_against_lock(file, tool, entry)` compares the SHA-256 of the file with `entry.sha256`, always, also for an entry that is `tofu`. A file that differs is removed and the error names the tool, the platform, both hashes and the URL. The tool name is an argument because a lock platform entry does not carry it.

`create_entry` downloads the artifact, hashes it and, when the manifest has `[verify].checksums`, downloads that file into a scratch folder, parses it and compares. The `sha256sum` format is `<64 hex>  <name>` or `<64 hex> *<name>`, one per line; CRLF and blank lines are tolerated, upper-case digits are read as lower-case; any other line makes the file unreadable (a file that is not understood is not trusted). The name is matched exactly with the last segment of the artifact URL: no line, or two lines, for it is an error. The entry is `verified = ["checksums:sha256sum"]` when the file matched, `["tofu"]` when the manifest has no checksum file, and an error, with no entry, when it did not match. A manifest with `provenance` gets the same two values and nothing more: the kinds it declares come back in `unverified_provenance` so that a command can say they were not checked. The downloaded files are removed before the call returns.

## Extract

`extract(archive_file, kind, bin_path, destination, limits)` reads `tar.gz`, `tar.xz` and `zip` itself, entry by entry, and writes each one: no library's own unpack is called. `Archive::None` copies the file to `bin_path`. The destination must be an empty directory or absent (a symlink is not followed); on any error what was written is removed, so it is empty or absent again, and nothing is written beside it.

Refused, each with its own code and the path of the entry as the archive spells it:

- an absolute path, a `..` component (also `a/b/../c`), a drive letter or a colon, a backslash, a NUL, an empty or non-UTF-8 path, on every platform;
- two entries whose paths are equal after Unicode case folding (each character upper-cased then lower-cased, so the eszett folds to `ss`), also when only a directory of the path differs;
- a symlink whose target is empty, absolute, has a backslash or a drive letter, goes above the root, or goes above it once the other links of the archive are followed (`p/q -> ..` and `r -> p/q/..`), or loops;
- an entry written through a symlink the same archive created (links are created after every regular file, and nothing is ever written under a link path);
- hard links; devices, FIFOs, sockets and any entry that is not a file, a directory or a symlink; setuid and setgid files;
- a path listed twice with different content or a different kind (the same content twice is extracted once; a zip that repeats a name is refused whatever it holds, because the zip reader keeps one entry per name);
- more entries, bytes, path bytes or levels than the limits. Bytes are counted on what is really produced, never on a header, and the decompressed stream has its own cap (the limit plus headers and padding) for what no entry accounts for;
- a truncated or corrupt archive, an entry that ends before its header says, an xz stream with a SHA-256 check (`lzma-rs` reads CRC32 and CRC64 only).

Files keep their mode bits on Unix, without setuid and setgid; directories are made `755`; the file of `bin_path` gets its execute bits. `bin_path` must exist, be a regular file and be reached without a link, else CBK-0488; a top folder of the archive is not stripped. On Windows there are no mode bits, and a symlink is created with `symlink_file` or `symlink_dir`, which needs the privilege to create symlinks.

`tar.xz` is decoded by `lzma-rs` on a thread that feeds the reader `tar` pulls from, through a channel of a few blocks: nothing is spooled to disk and the decoder never runs ahead of the entries. A 22 MB tar in an xz made by the system `xz` is read in a quarter of a second in a release build.

## Error codes

Each error has a code, what, why, fix, a docs link and a location (the URL or file, and for an extraction the path of the entry in `key`). The codes are `CBK-0456` to `CBK-0489`.

- CBK-0456: a URL that is refused before any connection: not `https://`, a space or control character, a backslash, an empty host, userinfo, a bad port. Write a plain `https://host/path`.
- CBK-0457: the network is off (`CODEBASE_OFFLINE=1` or an offline call). Unset it, or install from the files already downloaded.
- CBK-0458: a redirect to a URL that is refused (a downgrade to `http://`, userinfo), or without a target. Use the final URL in the manifest.
- CBK-0459: more redirects than `max_redirects`. Use the final URL in the manifest, or raise the limit.
- CBK-0460: the connection failed or was lost: DNS, proxy, TLS, a reset, a body shorter than announced. Check the network and the proxy variables.
- CBK-0461: the server answered with a status that is not `200` or a redirect. Check the URL and the version.
- CBK-0462: no connection within `connect_timeout`, or no byte within `idle_timeout`. Try again or raise the limit.
- CBK-0463: a download over `max_download_bytes` (or a checksum file over `max_checksums_bytes`). Raise the limit if the file is that large.
- CBK-0464: an archive with more entries than `max_entries`.
- CBK-0465: an archive that produced more than `max_extracted_bytes`, counted on the bytes written.
- CBK-0466: an entry path longer than `max_path_bytes`.
- CBK-0467: an entry path deeper than `max_depth`.
- CBK-0468: a file could not be read, written, created or removed. Check the permissions and the free space.
- CBK-0469: the SHA-256 of a download is not the one of the lock. The file is removed. Do not install it; review the release and lock the tool again if it was replaced on purpose.
- CBK-0470: a line of the checksum file is not in the `sha256sum` format, or the file is not UTF-8.
- CBK-0471: the checksum file lacks the name of the artifact, or lists it twice.
- CBK-0472: the SHA-256 of the artifact is not the one of the checksum file. No entry is made.
- CBK-0473: the manifest has no artifact for the platform. Add the platform to an `[[artifact]]`.
- CBK-0474: an absolute path in an archive.
- CBK-0475: a `..` component in an archive path.
- CBK-0476: a drive letter or a colon in an archive path.
- CBK-0477: a backslash in an archive path.
- CBK-0478: a NUL in an archive path.
- CBK-0479: an archive path that is empty or not UTF-8.
- CBK-0480: two entries whose paths differ only by case.
- CBK-0481: a symlink whose target resolves outside the root, directly or through other links, or loops.
- CBK-0482: a hard link.
- CBK-0483: a device file, FIFO, socket or other entry that is not a file, a directory or a symlink.
- CBK-0484: a file with a setuid or setgid bit.
- CBK-0485: an entry written through a symlink that the archive created.
- CBK-0486: a path listed twice with different content or kind.
- CBK-0487: an archive that cannot be read: truncated, corrupt, or an xz feature that is not supported.
- CBK-0488: `bin_path` is not a path inside the archive, is missing, is not a regular file, or goes through a link. Fix `bin_path` in the manifest.
- CBK-0489: the destination of an extraction is not an empty directory or an absent path.

A manifest or a version that `codebase-tools` refuses comes back with the code `codebase-tools` gave it (`CBK-0434` for a version that is not a plain version).

## Known limits

- Case folding is per character (Unicode upper-case then lower-case); Unicode normalisation (the NFC and NFD forms that macOS treats as equal) is not applied.
- Windows reserved names (`CON`, `NUL.txt`) and trailing dots or spaces are not refused: a component with a colon or a backslash is.
- The pax and GNU long-name records of a tar are read whole by the `tar` crate; the cap of the decompressed stream bounds them.
- The symlink rules are tested on Linux; on Windows the code that creates a link is not run by the tests of this repository's CI beyond compilation.
- The idle timeout of a download is the per-read timeout of `ureq`; a thread that reads a body is never left behind.
