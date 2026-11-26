+++
id = "MIS-0020"
title = "Fetch and verify: download over HTTPS, check against the lock, extract safely"
initiative = "INI-0003"
status = "review"
depends_on = ["MIS-0019"]
decided = ["DEC-0018", "DEC-0019", "DEC-0039"]
touches = ["crates/codebase-fetch/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/", "design/11-architecture-and-codebase.md", "tests/fixtures/fetch/", "tests/expect/fetch/", "docs/tools.md", "docs/fetch.md"]
risk = "T2"
needs_owner = []
+++

## Objective

A new crate, `codebase-fetch`, downloads the artifact a manifest names for a platform, checks it against the lock, and extracts it into a directory it is given, refusing every hostile archive. It also creates a lock entry for a platform from a download (the hash, and the checksum file when the manifest has one). It does not install into the store (MIS-0021), does not touch `codebase.lock` (MIS-0022), and verifies no signature or provenance (a later mission: NB-0018).

## Why

This is the code that puts bytes from the network on a developer's disk and runs them later. `design/05` §5 says the lock is the trust anchor and `design/07` §6 lists what extraction must refuse. Both have to be tested against attackers, not only against good archives.

## Constraints

### Crate and dependencies

- The crate is `crates/codebase-fetch`, with `codebase-tools` (manifest, lock, platform ids) and `sha2` as dependencies. It is separate from `codebase-tools` so that the HTTP and archive libraries stay out of the crates that only read manifests and locks (`design/11` §2 listed one `codebase-tools` crate for all of it; this mission adds one line to `design/11` §2 for the split, and nothing else of that file).
- The owner's choices, from the crates.io listing of 2026-11-26 (versions to be checked again with `cargo info` and pinned exact, no `^`): `ureq` 3.5.2 (blocking HTTP client, rustls) for HTTPS, `flate2` 1.1.11 with the pure Rust backend for gzip, `tar` 0.4.46 to read tar entries, `zip` 9.8.2 to read zip entries, and a pure Rust xz decoder (`lzma-rs`, or `liblzma` only if `lzma-rs` cannot read the Node and Bun release archives) for `tar.xz`. Default features off, only the ones needed. Each is permissive: `cargo deny check` must pass with the licence list as it is. The licence `CDLA-Permissive-2.0` (the data licence of the Mozilla root certificates, pulled by `webpki-roots` and `webpki-root-certs`) is added to the list by the owner (2026-11-26); `ring` (`Apache-2.0 AND ISC`, builds C and assembly with `cc`) is accepted as the TLS crypto provider. Any other licence that is not on the list is a reason to stop and ask, never to edit `[licenses]`.
- Each of these crates goes in `deny.toml` as a ban with `wrappers = ["codebase-fetch"]` and a failing fixture in `cargo xtask lint-selftest`, like `gix` and `imara-diff`. `codebase-fetch` itself is wrapped by `codebase` only.
- `unsafe` stays forbidden; no `unwrap`, `expect`, `panic` or indexing in library code. No `std::process::Command`.

### Download

- `fetch(url, limits, transport) -> Result<Bytes on disk>`: streams to a file in a directory it is given (never to memory), computing the SHA-256 while it writes. `transport` is a trait; the production one is `ureq`, tests also use an in-memory one. A second constructor, `HttpTransport::loopback_http_for_tests()`, accepts `http://127.0.0.1:<port>` and nothing else, so that a test can serve archives from a local server written with `std::net` (no server dependency).
- URL hygiene (NB-0016): refused before any connection, with a diagnostic, a URL that is not `https://`, with a control character or a space, with an empty host, or with userinfo (`user@host`). At most 5 redirects; a redirect to anything but `https://` is refused (no downgrade), and `Authorization` headers are never sent (this mission sends no credentials).
- Limits, in a `Limits` value with these defaults: 1 GiB downloaded, 30 s to connect, 120 s without a byte, 100 000 entries and 4 GiB extracted per archive, 4096 bytes per path, 64 levels of depth. A limit hit is an error naming the limit, the value and how to raise it, and removes the partial file.
- `HTTPS_PROXY`, `https_proxy` and `NO_PROXY` are honoured. `CODEBASE_OFFLINE=1` (or an `offline` value in the call) refuses any network access with its own diagnostic. Custom CA bundles and `doctor --network` are out of scope.

### Verify

- `verify_against_lock(file, entry)`: the SHA-256 of the file equals the lock entry's `sha256`, else an error naming the tool, the platform, both hashes and the URL, and the file is removed. Done always, even when the lock entry says `tofu`.
- `create_entry(manifest, version, platform, transport, dir) -> NewEntry`: downloads the artifact, hashes it, and when the manifest has `[verify].checksums` downloads that file too and parses it (`sha256sum` format: `<64 hex>  <name>` or `<64 hex> *<name>`, one per line, CRLF tolerated, the name matched against the artifact's file name, a missing or duplicated name is an error) and compares. The result is a lock platform entry (`url`, `sha256`) with `verified = ["checksums:sha256sum"]` when the checksum file matched, and `["tofu"]` when the manifest has none; a mismatch is an error and no entry is made. A manifest that declares `provenance` still yields `["tofu"]` or `["checksums:sha256sum"]` only (nothing is claimed that was not checked), and the result carries `unverified_provenance: Vec<kind>` so a command can say so.
- `codebase-fetch` never writes `codebase.lock` and never reads the repository.

### Extract

- `extract(archive_file, kind, bin_path, destination, limits)`: extracts a `tar.gz`, `tar.xz` or `zip` (the kinds of MIS-0018; `none` is a single file copied to `bin_path`) into `destination`, which must be empty or absent, by reading the entries itself and writing each one, never by calling a library's own unpack. The rules of `design/07` §6, each refused with its own code and the entry's path: absolute paths; `..` components; drive letters and `\` separators on every platform; NUL; an entry whose path, after Unicode case folding, equals an earlier entry's or falls outside the root; a symlink whose target resolves outside the root; hard links; device files, FIFOs and sockets; setuid and setgid bits (other mode bits are kept on Unix and ignored on Windows); a file entry written through a symlink that the same archive created (links are created after all regular files, and a regular file whose parent is a link is refused); the limits above, checked on the bytes really produced, not on the sizes the header claims; a duplicate entry with different content.
- After extraction, `bin_path` must exist inside `destination`, be a regular file, and (on Unix) be made executable; else an error naming `bin_path`. A leading single top folder is not stripped: the manifest's `bin_path` says where the binary is.
- Extraction is into `destination` as given. Atomic rename into the store is MIS-0021's; on any error `extract` removes what it wrote.
- Codes from `CBK-0456`, listed once each in `docs/fetch.md`; DEC-0039 for every message. Check that none collides with the codes of the other crates.

## Spikes

S1, at the start: with the five crates pinned, `cargo deny check` passes (with `CDLA-Permissive-2.0` added as above) and `cargo build -p codebase-fetch` works on Linux, with the pure Rust backends for compression and `ring` for TLS (the only C in the build). Record the result in the Log. A failed licence check or a C compiler requirement stops the mission (`blocked`), it is not worked around. S2: the xz decoder reads a `tar.xz` made by the system `xz` of 20 MB of mixed content within 30 s in a release test run; if not, record the time and keep `tar.gz` and `zip` as the supported kinds with `tar.xz` returning an explicit "not supported yet" error, and say so in the Log for the owner.

## Out of scope

Signatures and provenance (GitHub attestations, sigstore, minisign, PGP): NB-0018. The store, locks between processes, `--frozen`, offline reinstall from `.downloads` (MIS-0021). The commands (MIS-0022). Version resolution (`design/05` §4). Credentials and private tools. Mirrors. Custom CA bundles.

## Context

`design/05` §5, §7, §8; `design/07` §6, §8 (threat model); `design/11` §2, §6; MIS-0018, MIS-0019 and `docs/tools.md`; notebook NB-0016, NB-0018; DEC-0018, DEC-0019, DEC-0039; `xtask/src/selftest.rs` for how a ban gets its failing fixture.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the dependencies are accepted and boxed in | S1 recorded; `cargo deny check` passes; `cargo xtask lint-selftest` fails on a fixture where `ureq`, `flate2`, `tar`, `zip` or the xz decoder is used outside `codebase-fetch`, and passes inside it; `cargo clippy --workspace --all-targets --locked -- -D warnings` is clean |
| J2 | download and URL hygiene | `cargo nextest run -p codebase-fetch --test fetch`: against a loopback server written in the test, a good download streams to a file and its SHA-256 equals the served bytes'; a redirect to `http://` is refused, a redirect to another `https://` path (served by the in-memory transport) is followed, six redirects are refused; the URLs with a space, a newline, a NUL, no host, userinfo, `http://` are each refused before any connection (the server counts zero requests); a download over the byte limit is refused and leaves no file; a stalled server hits the idle timeout; `CODEBASE_OFFLINE=1` refuses with no connection |
| J3 | verification against the lock and creation of entries | `cargo nextest run -p codebase-fetch --test verify`: a file whose hash differs from the lock entry's is refused and removed, for an entry `tofu` too; `create_entry` with a good checksum file gives `["checksums:sha256sum"]` and the right hash, with no checksum file `["tofu"]`, with a wrong hash an error and no entry, with a checksum file that lacks or duplicates the artifact's name an error, with both line formats (`  ` and ` *`) and CRLF accepted; a manifest with `provenance` returns it in `unverified_provenance` and claims nothing more |
| J4 | hostile archives are refused and good ones extracted | `cargo nextest run -p codebase-fetch --test extract`: for each of `tar.gz`, `tar.xz` (or the explicit refusal of S2) and `zip`, a good archive with a nested directory, an executable and an internal symlink extracts byte for byte with the modes `tests/expect/fetch/modes.txt` says and `bin_path` found and executable; each hostile archive of `tests/fixtures/fetch/hostile/` (built by the tests with the crates' writers or by hand, never downloaded) is refused with its own code and path and leaves `destination` empty or absent: absolute path, `..`, `a/../../b`, drive letter, backslash, NUL, case-fold duplicate (`A` and `a`), symlink out of the root, symlink then a file through it, hard link, device file, FIFO, setuid file, a tar bomb past the entry count, a gzip bomb past the byte limit whose header claims a small size, a path over 4096 bytes, a depth of 65, a duplicate entry with other content, a truncated archive; a missing or non-regular `bin_path` is refused |
| J5 | nothing leaks, and the whole suite is green | the tests of J2 to J4 leave no temporary file in the directory given to them; the whole `cargo nextest run --workspace --locked`, clippy and `cargo deny check` are clean; every code of the crate is listed once in `docs/fetch.md` and none collides with another crate's |

## Stop when

S1 fails (a licence not on the list, a crate that needs a C compiler or `unsafe` of our own). An extraction rule of `design/07` §6 cannot be done on one of the three systems (for example the case-fold check on Windows or a symlink that cannot be created there): record it and ask. A check needs a signature or provenance verification to pass: that is not this mission.

## Log
- 2026-11-26, orchestrator: the first coder run stopped on S1 (`webpki-roots` is `CDLA-Permissive-2.0`, not on the list; `ring` needs a C compiler). Decision, taken by the orchestrator under the owner's standing delegation and to be reversed on the owner's word: add `CDLA-Permissive-2.0` to `deny.toml` (permissive, a data licence, no GPL family involved) and accept `ring` with a C compiler on the machines that build `codebase` (CI runners have one; users install binaries). Pure Rust TLS providers are not chosen: they are less audited. Contract text of S1 and of the dependency paragraph updated; nothing else changed.
- 2026-11-26, coder, S1 PASSED (after the owner's decision above, on origin/main 177c5e8). `cargo info` gives ureq 3.5.2, flate2 1.1.11, tar 0.4.46, zip 9.8.2, lzma-rs 0.3.0; pinned exact in `[workspace.dependencies]`, default features off: ureq `rustls` (ring and the webpki roots), flate2 `rust_backend`, tar without `xattr`, zip `deflate-flate2` (stored and deflate only, no encryption), lzma-rs. `cargo build -p codebase-fetch` works; `cargo deny check` says `advisories ok, bans ok, licenses ok, sources ok` with the licence list as it stands on main. The only C in the build is `ring`. The ban on `flate2` also lists `zip` as a wrapper, because `zip` depends on it.
- 2026-11-26, coder, S2 PASSED. A `tar.xz` of 22 231 040 bytes of tar (7 MB random, 6 MB zeros, 4 MB text, a binary, a library part), made by the system `xz` (`xz -T1`, 8.4 MB compressed), is read by `lzma_rs::xz_decompress` in a release build in 0.25 s (0.28 s with `xz -9e`, 0.25 s with 4 MiB blocks and `-T4`). Limits found: lzma-rs refuses a stream whose integrity check is SHA-256 (`xz -C sha256`: "Unsupported SHA-256 checksum"); CRC32 and CRC64 (the `xz` default) work. It has no `Read` decoder, only a `Write` one: the fetch crate runs it in a scoped thread behind a bounded channel, so nothing is spooled to disk. `liblzma` is not needed.
- 2026-11-26, coder, J1 to J5 done on `claude/mis-0020-fetch-and-verify` (9 commits, tests first for each milestone; the report is in the coder's final message because `work/runs/MIS-0020/report.md` could not be written by the session). fmt, clippy and `cargo deny check` clean; `cargo nextest run --workspace --locked` 758 passed, 8 skipped; `cargo nextest run -p codebase-fetch` five times in a row 47 passed each. Hostile archives: 43 cases built by the tests (tar as gz and xz, zip), each refused with its own code and path, destination empty or absent, nothing beside it; 27 broken versions of the code (mutations) each caught by a test. Not run: macOS, Windows; the Windows symlink code is compiled by CI only. Where the contract left room, the coder chose (for the owner to confirm): `fetch(url, dir, options, transport)` with `Options { limits, offline }`; `verify_against_lock(file, tool, entry)` takes the tool name; `create_entry` removes the files it downloads; a zip that repeats a name is refused whatever it holds (the zip reader hides repeated names); any `..` and any colon in an archive path is refused; setuid and setgid are refused on files, directory modes are not kept (755); `lzma-rs` cannot read an xz stream with a SHA-256 check (explicit error).
