# MIS-0020 report (fetch and verify)

Written by the orchestrator from the coder's final message (the coder's session could not create this file). Nothing below was re-verified by the orchestrator. The first coder run stopped `blocked` on S1 (`CDLA-Permissive-2.0`, `ring`); the owner's delegate allowed the licence and `ring` (PR 34) and the coder resumed.

Status: `review`, branch `claude/mis-0020-fetch-and-verify` at 2816bcf, base 177c5e8. No pull request. Lane `full`.

## Commits

db404ca J1 tests (13 lint-selftest fixtures); 635e1cc J1 code; 3749be6 and 85c748b J2; f415f12 and 24cd705 J3; ae2876f and 96097bd J4; 0cfd90d J5; 2816bcf status and Log.

## Spikes

S1 passed: ureq 3.5.2, flate2 1.1.11, tar 0.4.46, zip 9.8.2, lzma-rs 0.3.0 pinned exact, default features off; `cargo deny check` ok with the list as on main; the only C is `ring`. The `flate2` ban also wraps `zip`. S2 passed: a 22 MB tar in an xz made by the system `xz` is read by `lzma-rs` in 0.25 s (release); `lzma-rs` refuses an xz stream with a SHA-256 check (explicit error, tested); it has no `Read` decoder, so the crate runs it on a scoped thread behind a bounded channel.

## Results (Linux)

fmt clean; clippy clean; nextest 758 passed, 8 skipped; `cargo deny check` ok; `cargo nextest run -p codebase-fetch` 5 times in a row, 47 passed each. Not run: macOS, Windows (Windows symlink code is compiled by CI only).

## Milestones to checks

J1: S1 in the Log, deny, `cargo xtask lint-selftest` (`*-outside-fetch` refused, `*-in-fetch` passes, `fetch-outside-binary` refused). J2: `tests/fetch.rs` (streaming and hash, redirects to http refused, five followed and six refused, 25 URLs refused before any connection, byte limit, idle timeout, offline, proxy variables). J3: `tests/verify.rs` (hash mismatch removed even for `tofu`, checksum file formats and name rules, provenance reported and nothing claimed). J4: `tests/extract.rs` (good archives in 3 formats byte for byte with `modes.txt`; 43 hostile cases from `tests/fixtures/fetch/hostile/cases.txt`, expectations in `tests/expect/fetch/hostile.txt`, each in every format, destination absent and empty; bad `bin_path`). J5: no leaks (directory listed after every failure), `tests/codes.rs` (codes CBK-0456 to CBK-0489 listed once in `docs/fetch.md`, no collision).

## Checks on the old code

Stubs of each tests commit: `fetch` 0 passed 15 failed, `verify` 1 passed 13 failed, `extract` 3 passed 12 failed (the three read only expectation files and sources). Mutation runs, one at a time and restored: absolute path, `..`, drive letter, backslash, NUL, case folding (three variants), write through a link, link chains, lexical link check, absolute link target, setuid/setgid, entry count, bytes, path bytes, depth, duplicate content, zip repeated names, special files, hard links, cleanup after an error, `bin_path` regular, non-empty destination: each caught. One survives: the `produced != size` check of a tar entry that ends early (the `tar` crate fails first).

## Tests fixed after their commit (all in `tests/extract.rs`, none weakens an assertion)

A helper closure read the first run's directory; a path meant to be 21 bytes was 20; the system-`xz` test built 19.6 MB under its own > 20 MiB assertion; the repeated-zip-name test accepted "extracted or unreadable" and now asserts CBK-0486 (`hostile.txt` gained `duplicate-other-content@zip`). Added after the code: `symlink-outside-before-bomb`, `cut-tar-whole-gzip`, `tests/codes.rs`.

## Deviations

`fetch(url, dir, options, transport)` with `Options { limits, offline }` and `CODEBASE_OFFLINE` read by `fetch`; `verify_against_lock(file, tool, entry)`; `create_entry(manifest, version, platform, transport, dir, options)` deletes the files it downloads (MIS-0021 may want a variant that keeps the artifact); `Limits` gains `max_redirects` (5) and `max_checksums_bytes` (1 MiB); redirects are followed by `fetch` (ureq `max_redirects(0)`), relative `Location` resolved.

## Interpretations left to the owner

URL checks by hand (control character or white space, backslash, `@` before the path, port outside 1 to 65535 refused); checksum file strict (a non-`sha256sum` line makes it unreadable, the name matches the last URL segment, upper-case digits accepted); archive paths: any `..` refused, any colon read as a drive letter, UTF-8 only, case-fold per character; setuid and setgid refused on files, directories made 755; same path twice with same content extracted once, a zip that repeats a name refused; symlink targets checked as text and again through the other links, links created after regular files, hard links refused, loops refused; tar types 7, GNU sparse and unknown refused; the decompressed stream has its own cap; paths in errors escaped and cut at 256.

## Open points

macOS and Windows not run. Case folding is per character: Unicode normalisation (NFC and NFD) and Windows reserved names (`CON`) are not covered, and `docs/fetch.md` says so. Node and Bun archives not tried (xz CRC64 assumed, SHA-256 check refused). The `tar` crate reads pax and GNU long-name records whole; only the stream cap bounds them.
