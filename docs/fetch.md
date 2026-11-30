# Fetch: download, verify, extract

`crates/codebase-fetch` puts the bytes of a tool on a developer's disk: it downloads the artifact a manifest names for a platform, checks it against the lock, and extracts it into a directory it is given, refusing every hostile archive (`design/05` section 5, `design/07` section 6). It also makes a lock entry for a platform from a download. It is separate from `codebase-tools` so that the HTTP, TLS and archive libraries stay out of the crates that only read manifests and locks; `deny.toml` lets only this crate use `ureq`, `flate2`, `tar` and `zip`, and only `codebase` use this crate.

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
| `max_entries` per archive (every entry, and every directory an entry path implies) | 100 000 | CBK-0464 |
| `max_extracted_bytes` per archive | 4 GiB | CBK-0465 |
| `max_path_bytes` | 4096 | CBK-0466 |
| `max_depth` (path components) | 64 | CBK-0467 |
| `max_checksums_bytes` | 1 MiB | CBK-0463 |
| `max_record_bytes` (a tar long name, long link or pax record; never above 16 times `max_path_bytes`, 64 KiB at least) | 64 KiB | CBK-0491 |
| `max_names_bytes` (the names and link targets an extraction keeps: each path component once as spelled and once folded, each link target; and, counted on their own, the bytes of all the pax records of a tar) | 32 MiB | CBK-0492 |
| `max_central_directory_bytes` (the central directory of a zip, checked on its end record before it is read) | 32 MiB | CBK-0492 |

A limit that is hit names itself, its value and how to raise it.

## Verify

`verify_against_lock(file, tool, entry)` compares the SHA-256 of the file with `entry.sha256`, always, also for an entry that is `tofu`. A file that differs is removed and the error names the tool, the platform, both hashes and the URL. The tool name is an argument because a lock platform entry does not carry it.

`create_entry` downloads the artifact, hashes it and, when the manifest has `[verify].checksums`, downloads that file into a scratch folder, parses it and compares. The `sha256sum` format is `<64 hex>  <name>` or `<64 hex> *<name>`, one per line; CRLF and blank lines are tolerated, upper-case digits are read as lower-case; any other line makes the file unreadable (a file that is not understood is not trusted). The name is matched exactly with the last segment of the artifact URL: no line, or two lines, for it is an error. The entry is `verified = ["checksums:sha256sum"]` when the file matched, `["tofu"]` when the manifest has no checksum file, and an error, with no entry, when it did not match. A manifest with `provenance` gets the same two values and nothing more: the kinds it declares come back in `unverified_provenance` so that a command can say they were not checked. The downloaded files are removed before the call returns.

## Extract

`extract(archive_file, kind, bin_path, destination, limits)` reads `tar.gz` and `zip` itself, entry by entry, and writes each one: no library's own unpack is called. `Archive::None` copies the file to `bin_path`. **`tar.xz` is not supported yet.** `extract` refuses `Archive::TarXz` before it opens the file or touches the destination (CBK-0490): the only xz decoder available holds a whole block in memory, a block of a few kilobytes can unpack to gigabytes, and no scan of the stream was found that reads it the way the decoder does (a reviewer built a 61 KB file that a scanner of the chunk headers measured as 512 bytes and the decoder expanded to 400 MiB). A streaming xz decoder with a limit on its output is needed first. The manifest still accepts `archive = "tar.xz"`; use the `tar.gz` or `zip` artifact of the tool, where the vendor publishes one.

The kinds `extract` reads are one list, `codebase_fetch::EXTRACTABLE` (`tar.gz`, `zip`, `none`; `can_extract(kind)` tells whether a kind is in it), and supporting `tar.xz` later is adding it there. The commands use the same list before they lock anything: `codebase tool add` and `codebase setup` (without `--frozen`, for a tool or a platform the lock lacks) refuse, before any download and with `codebase.toml` and `codebase.lock` as they were, a platform whose artifact is of a kind outside it, with CBK-0490 naming the tool, the platform and the archive kind (`docs/cli.md`). A lock entry is therefore never made that no machine can install from. The constant of the code is `codes::NOT_EXTRACTABLE` (it was `XZ_UNSUPPORTED` before MIS-0031; the code did not change).

The destination must be an empty directory or absent (a symlink is not followed); on any error what was written is removed, so it is empty or absent again, and nothing is written beside it.

Refused, each with its own code and the path of the entry as the archive spells it:

- an absolute path, a `..` component (also `a/b/../c`), a drive letter or a colon, a backslash, a NUL, an empty or non-UTF-8 path, on every platform;
- two entries whose paths are equal after Unicode case folding (each character upper-cased then lower-cased, so the eszett folds to `ss`), also when only a directory of the path differs;
- a symlink whose target is empty, absolute, has a backslash or a drive letter, goes above the root, or goes above it once the other links of the archive are followed (`p/q -> ..` and `r -> p/q/..`), or loops;
- a symlink whose name or target has a character that is not plain ASCII, or a component that ends in a dot or a space (other than `.` and `..`), on every platform (CBK-0481). This is a deliberate limit: links are checked by comparing names, and macOS takes the NFC and NFD forms of a name for one (`d/é -> ..` with `é` as one code point, then `d/y -> é/../..` with `é` as `e` and an accent, leaves the root there and not here), as Windows takes `a.` and `a ` for `a`. Files and directories may have such names; only links are looked up through;
- an entry written through a symlink the same archive created (links are created after every regular file, and nothing is ever written under a link path);
- hard links; devices, FIFOs, sockets and any entry that is not a file, a directory or a symlink; setuid and setgid files;
- a path listed twice with different content or a different kind (the same content twice is extracted once; a zip that repeats a name is refused whatever it holds, because the zip reader keeps one entry per name);
- more entries, bytes, path bytes or levels than the limits. Every entry counts, a pax global record and the root entry (`./`) included, and so does every directory an entry path implies (`a/b/f` alone is three); a directory listed after a file that implied it counts twice. Bytes are counted on what is really produced, never on a header, and the decompressed stream has its own cap (the limit plus headers and padding) for what no entry accounts for;
- more bytes of names and link targets than `max_names_bytes` (CBK-0492);
- a zip whose end does not have one meaning, refused before the zip reader is given the file (CBK-0487): no end record; a last end-record signature that is not a record ending the file (the zip reader looks from the end backwards and takes the first record that holds, so a signature in the comment of the real record would be read first); bytes after the end record and its comment; a central directory that does not end where the end record (or the ZIP64 end record) starts, or whose headers, walked the way the reader walks them, do not end there; a ZIP64 end record that is not right before its locator or has extensible data; several disks; a central directory header with more than 8 extra fields. A zip whose end record claims more entries than `max_entries` (CBK-0464) or a central directory over `max_central_directory_bytes` (CBK-0492) is refused at the same point;
- zip entries that overlap: two names on one local header, data that runs into another entry or into the central directory (CBK-0487);
- a tar GNU long-name, long-link or pax record over `max_record_bytes` (CBK-0491); a pax header of more than 64 records (CBK-0491); pax records of more than `max_names_bytes` in all (CBK-0492); a pax `size` record (it moves where the next entry starts, CBK-0487); a GNU sparse entry (type `S`), or an old GNU header (magic `ustar  `) whose `isextended` byte is set (CBK-0483): all refused at the header, before the `tar` crate reads further;
- a truncated or corrupt archive, an entry that ends before its header says (CBK-0487);
- a tar.gz whose first gzip member is followed by another (CBK-0487): the decoder reads one member, and `tar xzf` would extract the next. Bytes after the first member that do not start a gzip member are not looked at; what is left of the first member after the tar end blocks is decompressed, through the stream cap, and not parsed.

Files keep their mode bits on Unix, without setuid and setgid; directories are made `755`; the file of `bin_path` gets its execute bits. `bin_path` must exist, be a regular file and be reached without a link, else CBK-0488; a top folder of the archive is not stripped. On Windows there are no mode bits, and a symlink is created with `symlink_file` or `symlink_dir`, which needs the privilege to create symlinks.

### What is bounded

Each line names the test that checks it (`crates/codebase-fetch/tests/`).

- **A download:** the bytes (`max_download_bytes`, on the bytes that arrive and on `Content-Length`), the redirects, a checksum file (`max_checksums_bytes`), and the time without a byte (`idle_timeout`, `fetch.rs`, `verify.rs`).
- **An extraction:** the entries, the bytes produced, the bytes of a path and its depth, counted as the entries are read (`extract.rs`, the hostile cases and `a_limit_is_exact_...`); a file entry is streamed, never held.
- **tar records:** a GNU long name, long link or pax record costs at most `max_record_bytes` of memory, whatever it claims: 160 MiB records of each kind in a gzip stream peak at about 5 MB (`memory::a_huge_record_...`, in a child process, Linux only). The `tar` crate reads these whole, so a reader in front of it measures them with the crate's own framing and passes every byte on unchanged.
- **Sparse files:** none are read. The `tar` crate keeps a record of every extension header of a sparse entry in memory, so a GNU sparse entry, and any old GNU header with `isextended` set, is refused at its header: 64 MiB and 512 MiB chains of extension headers in a gzip stream are refused at about 5 MB of memory under `ulimit -v` of 1 GB (`memory::a_sparse_header_chain_...`). A POSIX header with a long prefix, whose byte 482 is a letter of the path, is not mistaken for one.
- **The pax `size` record** is refused: it overrides where the next entry starts, so a reader that measures records cannot follow the `tar` crate if it is allowed.
- **No xz:** `tar.xz` is refused up front, with nothing opened or created (`memory::a_tar_xz_is_refused_before_it_is_read`).
- **What an extraction keeps about an archive:** a table of nodes, one per file, directory and link made, each with its own component and its parent (not its whole path), at most `max_entries` of them, and at most `max_names_bytes` of names and link targets; for a zip, also what the `zip` crate holds of a central directory of at most `max_central_directory_bytes` and at most 8 extra fields per header. At the default limits the worst shapes measured, as the peak resident memory of the whole test process (`VmHWM`, a release build on Linux, `memory::` tests in `extract.rs`, each asserted under 150 MB):

  | Archive | Outcome | Peak |
  | --- | --- | --- |
  | tar.gz, 100 001 links whose names and targets fill `max_names_bytes` | CBK-0464 at the last entry | 55 MB |
  | zip, 100 000 headers of 200-byte names and 8 empty extra fields each (a 28 MB central directory) | refused at its first entry | 81 MB |
  | zip, 100 000 links of 120-byte names and 90-byte targets with 8 extra fields each: the zip reader and a full table together | refused at its last entry | 122 MB |
  | zip, 550 entries with an extra field of 60 000 bytes (a 33 MB central directory) | extracted | 36 MB |

  The archives of review round 3 now: 2 000 and 6 000 entries whose paths are 64 components of 62 bytes (4 031 bytes, each entry implying 63 directories of its own) stop at 100 000 nodes with CBK-0464, at 31 MB (they peaked at 531 MiB in the review and 545 MB here, and 6 000 aborted the process under 1 GB in the review); 10 000 links with names and targets of 4 000 bytes stop at the 2 797th with CBK-0492, at 37 MB (245 MB before); a 1.03 GB sparse zip whose ZIP64 end record claims 22 million entries is refused with CBK-0464 at 3.6 MB (the `zip` crate tried to allocate 3.5 GB); 600 entries with 60 000-byte extra fields, a 36 MB central directory, are refused with CBK-0492 at 3.5 MB.
- **Links:** each link is followed once through the other links of the archive, and what it resolves to is kept, so checking the links takes time in the total length of the targets, not in the number of hops times the links. A chain of 40 links is followed, 41 is a loop.
- **pax records:** the `tar` crate goes through every record of a pax header again for the entry that follows it, and through pax bytes at about 170 MB/s. So a pax header holds at most 64 records, and the pax records of an archive at most `max_names_bytes` bytes in all. Measured in a release build here (archives built by hand, run in the child process of the `memory::` tests): 67 000 units of a pax header of 65 535 bytes holding 13 107 records `5 a=\n` and an empty file (a 9.6 MB tar.gz) took 88.9 s before, stopping at the stream cap with CBK-0465 (94.9 s of CPU in the review), and are refused at the first header in under 1 ms; the variant of 10 922 records `6 a=b\n` took 75.9 s (83.8 s in the review), and under 1 ms. Pax headers of 64 records of 1 023 bytes up to the stream cap took 26.6 s with only the count of records, and are refused with CBK-0492 after 0.23 s; 99 999 headers of 64 records of 5 bytes (32 MB of pax records, under the limit) are extracted in 0.96 s (`a_pax_header_has_at_most_64_records`, `pax_record_bytes_count_...`, `memory::pax_headers_...`).
- **Time:** the bytes decompressed are bounded by the file for a zip (each byte of the file belongs to one entry at most, so no stream is read twice) and by the stream cap for a tar.gz; the pax records by the limits above; and the file system work by `max_entries` nodes and `max_extracted_bytes`. No other cost was found that grows faster than these, but that is what was measured, not a proof. Measured in a release build on this machine (`memory::zip_entries_over_one_stream_...`, `memory::deep_paths_...`, the pax figures above): 500 zip entries over one local header and 16.8 MB of empty deflate blocks are refused in 1 ms (19.4 s and accepted before, 24.9 s in the review); one zip entry of 256 MiB of empty deflate blocks takes 0.6 s; the 2 000-entry deep-path archive takes 16 s, nearly all of it the file system making and removing 100 000 nested directories (a Python script doing the same mkdir and rmtree took 10 s and 11 s).

## Error codes

Each error has a code, what, why, fix, a docs link and a location (the URL or file, and for an extraction the path of the entry in `key`). The codes are `CBK-0456` to `CBK-0492`.

- CBK-0456: a URL that is refused before any connection: not `https://`, a space or control character, a backslash, an empty host, userinfo, a bad port. Write a plain `https://host/path`.
- CBK-0457: the network is off (`CODEBASE_OFFLINE=1` or an offline call). Unset it, or install from the files already downloaded.
- CBK-0458: a redirect to a URL that is refused (a downgrade to `http://`, userinfo), or without a target. Use the final URL in the manifest.
- CBK-0459: more redirects than `max_redirects`. Use the final URL in the manifest, or raise the limit.
- CBK-0460: the connection failed or was lost: DNS, proxy, TLS, a reset, a body shorter than announced. Check the network and the proxy variables.
- CBK-0461: the server answered with a status that is not `200` or a redirect. Check the URL and the version.
- CBK-0462: no connection within `connect_timeout`, or no byte within `idle_timeout`. Try again or raise the limit.
- CBK-0463: a download over `max_download_bytes` (or a checksum file over `max_checksums_bytes`). Raise the limit if the file is that large.
- CBK-0464: an archive with more entries than `max_entries`, the directories its paths imply included, or a zip whose end record claims more.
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
- CBK-0481: a symlink whose target resolves outside the root, directly or through other links, or loops; or whose name or target is not plain ASCII or has a component that ends in a dot or a space.
- CBK-0482: a hard link.
- CBK-0483: a device file, FIFO, socket, GNU sparse entry (or old GNU header with `isextended` set) or other entry that is not a file, a directory or a symlink.
- CBK-0484: a file with a setuid or setgid bit.
- CBK-0485: an entry written through a symlink that the archive created.
- CBK-0486: a path listed twice with different content or kind.
- CBK-0487: an archive that cannot be read: truncated, corrupt, an entry that ends early, a pax `size` record, a zip whose end has more than one meaning or whose entries overlap, a second gzip member.
- CBK-0488: `bin_path` is not a path inside the archive, is missing, is not a regular file, or goes through a link. Fix `bin_path` in the manifest.
- CBK-0489: the destination of an extraction is not an empty directory or an absent path.
- CBK-0490: an archive of a kind outside `EXTRACTABLE` (today `tar.xz`, not supported yet): `extract` refuses it, and `codebase tool add` and `codebase setup` refuse to lock it. Use the `tar.gz` or `zip` artifact of the tool.
- CBK-0491: a tar GNU long-name, long-link or pax record over `max_record_bytes` (raise the limit if the archive is trusted), or a pax header of more than 64 records.
- CBK-0492: what an extraction keeps in memory about an archive is over its limit: names and link targets, or pax records, over `max_names_bytes`, or a zip central directory over `max_central_directory_bytes`. Raise the limit if the archive is trusted.

A manifest or a version that `codebase-tools` refuses comes back with the code `codebase-tools` gave it (`CBK-0434` for a version that is not a plain version).

## Known limits

What is not bounded, or not checked, today:

- **zip:** only one layout of the end of a zip is read (see above): a zip with a comment that holds the bytes of an end record, or with bytes appended after its end, or more than 8 extra fields in a header, is refused although other readers may accept it. A stored zip earlier in the file (a nested `.zip` or `.jar` as the last entry, as `zip -r -y` makes it) is read (`a_zip_made_by_info_zip_...`). A zip that repeats a name is refused whatever it holds.
- **The memory bound is measured, not proven:** the figures above are peaks of the shapes the tests build, at the default limits; raising `max_entries`, `max_names_bytes` or `max_central_directory_bytes` raises them.
- **Disk:** `max_extracted_bytes` counts the bytes written, not the blocks the file system allocates. On most file systems every file, directory and link takes an inode, and a non-empty file or a directory at least one block, whatever its size: up to `max_entries` of them, so the disk used can be well above the bytes counted for an archive of many small files. Not measured.
- **No total deadline on an extraction:** its time follows the size of the file and the number of nodes; 100 000 deep directories took 16 s, most of it in the file system.
- **The cap of the decompressed gzip stream** (the byte limit plus 1536 bytes per allowed entry plus 1 MiB) is in the code, and no test makes it fire on its own: the per-entry byte count fires first in every case built (the pax archives of round 5 reached it on the code before the pax limits, by hand, not in a test).
- **No total deadline on a download:** `idle_timeout` restarts with every byte, so a server that sends one byte a minute is never given up on; `connect_timeout` is handed to `ureq` and is not tested.
- **Case folding** is per character (Unicode upper-case then lower-case); Unicode normalisation (the NFC and NFD forms that macOS treats as equal) is not applied. Two files whose names differ only by normalisation are two files here and one on macOS, where the second replaces the first; links cannot use it, since their names and targets are plain ASCII. Not tested on macOS.
- **Windows:** reserved names (`CON`, `NUL.txt`), and trailing dots or spaces in the names of files and directories, are not refused (a component with a colon or a backslash is, and so is a trailing dot or space in a link); the code that creates a symlink is compiled by CI but no test of this repository runs it.
- **tar.xz** is not supported (CBK-0490), and so is nothing that needs an xz decoder.
- A tar cut at an entry boundary, with no end blocks, is accepted by the `tar` crate and so by this one.
- The tests that measure memory read `VmHWM` from `/proc/self/status` and run on Linux only.
