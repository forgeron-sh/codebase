+++
id = "TSK-0121"
title = "MIS-0069 leftovers: the stalled stream, the missing message round trip, two bans, config edges"
status = "triage"
priority = ""
source = "NB-0121 (archive/notebook/NB-0121-mis-0069-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0069/review.md` (verdict valid).

- **N1 (fix before MIS-0070).** The per-call timeout does not cover a ByteStream read once the headers arrived: a server that sends one byte a second held a 12 byte read for 12 s with a 2 s timeout. Bytes stay verified, so nothing is corrupted, but a sick server can hold a build thread. Bound the whole read (deadline around `read_from`), in `crates/codebase-remote/src/lib.rs`.
- **N2.** The byte for byte round trip of the request and response messages that C3 names is absent; the green bazel-remote run covers the field numbers in practice. Add golden encodings.
- **N3.** `h2` and `hyper` bans named in C1 are not in `deny.toml`, and `tonic-prost` has no failing fixture in `selftest.rs`.
- **N4.** `upload_stream` takes an `open` closure (for retries) instead of `&mut dyn Read`, and `Config` has a `backoff` field: neither is in the contract; both are documented in `docs/remote-cache.md` only in part.
- **N5.** An upload whose reader is longer than its digest keeps sending to the end before returning `Corrupt`; stop at the digest size.
- **N6.** Config edges: an endpoint without a port or with a query is accepted; a huge `backoff` can hang or overflow; the `authorization` header travels in clear text over `grpc://` (documented as for private networks).
- **N7.** `Io` and `Config` are extra `Error` variants, and NOT_FOUND is read through `Failed(5, _)` rather than a typed variant.
- **N8.** The pinned SHA-256 of bazel-remote 2.5.0 was computed, not published (written in `docs/remote-cache.md`).
