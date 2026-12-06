# MIS-0020 run summary (done after five coder rounds and four reviews)

Written by the orchestrator from the coder's and the three reviewers' messages (their sessions could not write files). The code is on branch `claude/mis-0020-fetch-and-verify` at f90f94d, not merged. Nothing here was re-verified by the orchestrator.

## State of the branch

New crate `crates/codebase-fetch`: download over HTTPS with URL hygiene, redirect and size limits, idle timeout, offline mode, proxy variables; verification against the lock and `create_entry` with `sha256sum` checksum files; extraction of `tar.gz` and `zip` into a given directory with the rules of `design/07` §6 (43 hostile cases in each format they apply to). `tar.xz` is refused up front with CBK-0490 (owner fallback). Codes CBK-0456 to CBK-0491. At f90f94d: fmt, clippy and `cargo deny check` clean, 768 tests passed on Linux, the crate's 57 tests stable over 3 runs; macOS and Windows not run.

## Rounds

- Round 0 (coder): S1 first stopped on `CDLA-Permissive-2.0` and `ring` (allowed by the owner's delegate, PR 34), then passed; S2 passed for `lzma-rs` (0.25 s for 22 MB).
- Round 1 (2cec771), not valid: B1 an xz block is decoded whole in memory (156 KB file, 2 GiB RSS, cap 64 MiB; 6 GiB aborts the process); B2 the `tar` crate reads GNU `L`/`K` and pax `x`/`g` records whole (1 GiB record, 2 GiB RSS). Fixed by an xz index scan and a tar record guard.
- Round 2 (853c72c), not valid: B1-bis the hand-written xz scanner and `lzma-rs` read LZMA2 chunks differently (61 KB file expands to 400 MiB, 1.2 MB aborts at 8 GiB); B3 the `tar` crate reads GNU sparse extension chains whole (2.7 bytes of RAM per stream byte, 512 MiB stream gives 1.4 GB); B2-doc false bounds in `docs/fetch.md`. Fixed by dropping tar.xz (owner fallback) and refusing sparse headers; docs rewritten.
- Round 3 (f90f94d), NOT VALID, so the mission is `blocked` (DEC-0052): the five earlier findings are fixed and the reviewer could not break them (8 000 tar.gz and 5 000 zip mutations: no abort, no panic, no escape). One new blocking finding:
  - B4: the table of paths is not bounded by `max_entries`. `Extractor::parents()` creates a directory and stores a path node for every prefix of every entry path, and only explicit entries are counted. A tar.gz of 2 000 files, each with a 4 031-byte path of 64 components (167 KB gzip), peaks at 531 MiB and 18 s; 6 000 entries abort the process under 1 GB; at the 100 000-entry limit about 26 GiB of memory and 6.3 million directories (whose blocks are outside `max_extracted_bytes`) from an 8 MB file. 10 000 symlinks with 4 000-byte names and targets peak at 244 MB (about 2.4 GB at the limit). `docs/fetch.md` says "several hundred megabytes": false.

## Not blocking by the letter, but serious (reviewer's N2 and N3)

- N2 zip memory: the central directory costs about 12 times the file when entries carry extra fields (3 000 entries with 60 000-byte extras: 197 MB file, 2.1 GB peak); the crate also pre-allocates by the claimed entry count (a 1.03 GB zip claiming 22 M entries tries 3.5 GB).
- N3 zip time: entries with distinct names that share one local header and one stream of empty stored deflate blocks produce no bytes, so `max_extracted_bytes` never fires: 500 entries over a 16.8 MB zip took 24.9 s and were accepted; extrapolated to the limits, hours to days. Fix idea: count bytes read from the compressed entry, or refuse overlapping local-header ranges.

## Options for the owner

1. Round 4, recommended: one more coder round and a fresh reviewer, scoped to memory and time accounting of the extractor, with a single budget: count every created node (implied directories included) against `max_entries`, a total budget for stored path bytes (or keep a hash of the folded prefix), a pre-check of the zip end-of-central-directory (entry count and directory size) before the crate loads it, a bound on the compressed bytes read per zip entry or refusal of overlapping local headers, `g` records counted, and the docs corrected to claim only what a test checks. The rest of the code held under three full-lane reviews.
2. Narrow the mission: keep only what is bounded (download, verify, `tar.gz`) and move `zip` to its own mission. Node and Bun archives are `tar.gz` or `zip` per platform, so Windows tools need zip eventually.
3. Accept the code with the docs corrected and B4, N2 and N3 as known limits: not recommended, a hostile 8 MB archive can take 26 GiB.

Also needed whichever option: a streaming xz decoder with an output limit (NB-0022), since release archives of some tools may only come as tar.xz.

## Resolution (2026-11-28)

Owner decision by the orchestrator under the standing delegation: option 1 (a fourth round scoped to memory and time accounting). Round 4 (5ecddb9) fixed B4, N2 and N3 of round 3. The fresh round-4 review (`review-4.md`) found the code valid and reproduced every figure of `docs/fetch.md`, and found three more real defects: 95 s of CPU for a 10 MB tar.gz through pax records, links that can escape through NFC/NFD equivalence on macOS, and a false refusal of zips holding a stored zip. Round 5 (57f5ba5) closed them: 64 pax records per header and a byte budget for pax data, link names and targets limited to plain ASCII without trailing dot or space, the last end-record of a zip is the one read, a second gzip member is refused. No fifth review: the round-5 tests fail on the previous head, and the residual risks are in the notebook (NB-0023 to NB-0026). The flow rule of three rounds was passed on the owner's explicit decision.

Not run anywhere: macOS and Windows locally (CI runs them), the macOS NFC/NFD escape itself.
