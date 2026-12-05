+++
id = "MIS-0069"
title = "A REAPI v2 cache client, tested against bazel-remote, that reads and writes the records and blobs of the local store and fails soft"
initiative = "INI-0006"
status = "done"
depends_on = ["MIS-0061", "MIS-0067"]
decided = ["DEC-0054", "DEC-0060", "DEC-0061", "DEC-0066", "DEC-0065"]
touches = ["crates/codebase-remote/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs", ".github/workflows/ci.yml", "docs/remote-cache.md", "docs/cache.md", "design/08-remote-cache-and-ci.md", "design/11-architecture-and-codebase.md", "work/decisions/DEC-0026-remote-cache.md", "work/initiatives/INI-0006-remote-cache-and-ci.md", "work/notebook/", "work/runs/MIS-0069/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

A new crate `codebase-remote` that talks to a REAPI v2 cache server (`ActionCache`, `ContentAddressableStorage`, `ByteStream`, `Capabilities`) with the digest function SHA-256, over gRPC (tonic), behind a **synchronous** API that the binary can call from `codebase run` without knowing about tokio. It is tested against a real bazel-remote in CI. Nothing in `codebase run` calls it yet (MIS-0070 wires it): this mission ends with a client that works and is proven, not with a feature.

## Why

INI-0006: share task results between CI and developer machines. `codebase-cache` already holds the record as REAPI messages (`ActionResult`, `Action`, `Command`, `Directory`, `Tree`, `Digest`; DEC-0054) and the local store is content addressed with the same SHA-256, so the remote is the same data over another transport. The wire is the risky part (gRPC, HTTP/2, batching limits, ByteStream resource names, retries), so it is proven alone first. `design/08` section 2 is the plan.

## Constraints

### C1. The crate and the dependencies

- `crates/codebase-remote`, library only, depends on `codebase-cache` (the messages and `Digest`) and on `tonic`, `tonic-prost`, `tokio`, `prost` (already pinned), exact versions, `default-features = false`. No `protoc`, no build script: the request and response messages that `codebase-cache::record` does not hold (`GetActionResultRequest`, `UpdateActionResultRequest`, `FindMissingBlobsRequest/Response`, `BatchUpdateBlobsRequest/Response`, `BatchReadBlobsRequest/Response`, `GetCapabilitiesRequest`, `ServerCapabilities` and the parts used, `ReadRequest/Response`, `WriteRequest/Response`, `google.rpc.Status`) are written as `prost` derives in this crate, field numbers copied from `remote_execution.proto` and `bytestream.proto` at the commit `e0c0554bfc8a37abf336c3e78070684367738e1d` already named in `codebase-cache`, and the clients are written by hand on `tonic::client::Grpc` with `tonic_prost::ProstCodec`.
- `deny.toml`: `tonic`, `tonic-prost`, `tokio` (and `h2`, `hyper`) wrapped by `codebase-remote` only; `codebase-remote` wrapped by `codebase` only; `codebase-cache`'s wrapper list gains `codebase-remote`. Each ban has its failing fixture in `xtask/src/selftest.rs`. `cargo deny check` stays clean (licences on the allow list, no GPL/AGPL/LGPL).
- TLS: `grpcs://` through rustls with the `ring` provider and the webpki roots (`ring` and `webpki-roots` are already in the lock through `ureq`); `grpc://` is plain, for a loopback or a private network, and says so in the docs.
- No `unsafe`, no `unwrap`/`expect`/`panic`/indexing in the library. A tokio runtime (current-thread, owned by the client, `block_on` per call) is private to the crate: no async type in a public signature.

### C2. The API

- `Config { endpoint: String (grpc:// or grpcs://host:port), instance_name: String, authorization: Option<Secret>, timeout: Duration, retries: u32 }` and `Remote::connect(&Config) -> Result<Remote, Error>` (lazy: no network until the first call). `Secret` never prints (its `Debug` and `Display` give `***`); the header is sent as a sensitive metadata value.
- `capabilities() -> Capabilities { max_batch_total_size_bytes, action_cache_update: bool, ... }`: refuses a server that does not list SHA-256 in `digest_functions` for the cache, or whose `low_api_version..=high_api_version` does not include 2.0 (`Error::Unsupported` with what it found). Called once per `Remote`, cached.
- `get_action_result(&Digest) -> Result<Option<ActionResult>, Error>` (NOT_FOUND is `Ok(None)`); `update_action_result(&Digest, &ActionResult)`; `find_missing(&[Digest]) -> Vec<Digest>` (batched under the server's limit); `upload_blobs(&[(Digest, Vec<u8>)])` (batched under `max_batch_total_size_bytes`, a blob over it goes through ByteStream); `upload_stream(&Digest, &mut dyn Read)` (ByteStream.Write, resource name `{instance}/uploads/{uuid}/blobs/{hash}/{size}`, chunks of at most 1 MiB, `finish_write`); `download_blob(&Digest, &mut dyn Write, max: u64)` (ByteStream.Read, resource `{instance}/blobs/{hash}/{size}`; BatchReadBlobs for a blob within the batch limit).
- **The remote is never trusted.** Every downloaded byte is hashed as it arrives and compared to the digest asked for; a mismatch is `Error::Corrupt` and nothing counts as written (the caller's writer got the bytes, so `download_blob` says in its contract that the caller writes to a temporary and keeps it only on `Ok`). A blob larger than `max` or than its digest's size is `Error::Corrupt`. An `ActionResult` that fails to decode is `Error::Corrupt`.
- `Error` is `Unavailable` (connect, DNS, UNAVAILABLE, DEADLINE_EXCEEDED, RESOURCE_EXHAUSTED after the retries), `Denied` (UNAUTHENTICATED, PERMISSION_DENIED), `Unsupported`, `Corrupt`, `Failed(code, message)`; every variant has `fn soft(&self) -> bool` = true for all of them (a remote failure never fails a build, `design/08` section 2, `remote_required = false`), and a `Display` that never contains the secret.
- Retries: exponential backoff (100 ms, doubling, cap 2 s, `retries` default 3) on UNAVAILABLE, RESOURCE_EXHAUSTED and DEADLINE_EXCEEDED only, never on the others; each call has `timeout` (default 30 s). The sleep is injectable for tests (no real sleeping in unit tests).
- Compression is not used (IDENTITY); the server's `supported_compressors` is read and ignored. `GetTree`, `Execution`, Remote Asset: not used.

### C3. Tested

- A fake REAPI server in `crates/codebase-remote/tests/` (in process, on a loopback port, written on `tonic::server::Grpc` by hand, an in-memory CAS and AC) for the logic and the faults: NOT_FOUND, missing blobs, a batch over the limit, a stream of several chunks, UNAVAILABLE twice then success (retry), UNAVAILABLE forever (`Unavailable` after `retries`), PERMISSION_DENIED (no retry), a blob whose bytes do not match its digest (`Corrupt`), a capabilities answer without SHA-256 (`Unsupported`), the secret absent from every `Display`/`Debug`.
- `tests/bazel_remote.rs`: the same round trip (upload an `Action`, `Command`, blobs small and large, an `ActionResult` with output files, stdout digest, an output directory `Tree`; `find_missing` before and after; `get_action_result`; download and compare) against a real bazel-remote, **ignored unless** `CODEBASE_BAZEL_REMOTE` names its `host:port`. Steps of the Linux `check` job in `.github/workflows/ci.yml` (before `Tests`, so the gate is one job) download the bazel-remote release asset at a pinned tag, **checks its SHA-256 against a value written in the workflow**, starts it on loopback with a temporary directory, and runs that test file (`cargo test -p codebase-remote --test bazel_remote -- --include-ignored`). A step that fails (hash, start, test) fails `check`; the other operating systems skip these steps.
- The unit-level messages round trip byte for byte against the encodings that `codebase-cache` already tests, for the `ActionResult` and the `Digest` they share.

### C4. Documented

`docs/remote-cache.md` (new): what the client speaks, `grpc://` versus `grpcs://`, the auth header, the bazel-remote recipe (htpasswd or mTLS at the server, the flags used by the CI job), the failure model (a remote failure is soft), what is not done (compression, GetTree, execution), and that the client is not wired into `codebase run` yet. `docs/cache.md` gets one pointer line. `design/08` section 2 says "built (MIS-0069)" for the client stack, with the real list of RPCs used. `design/11` section 2 gets the crate and its dependency direction.

## Out of scope

Wiring into `codebase run`, `[remote]` configuration keys, the trusted-ref write policy and its CI recipe (MIS-0070, DEC-0027 stays proposed), the OIDC-aware server, zstd, `GetTree`, sharding, test analytics, a cache server of our own, Windows and macOS builds beyond what the CI matrix already compiles.

## Context

`design/08-remote-cache-and-ci.md` sections 2 and 3, `design/11-architecture-and-codebase.md` section 2, `crates/codebase-cache/src/record.rs` (the messages), `crates/codebase-cache/src/store.rs` (what the local store holds), DEC-0054, DEC-0026 (proposed, accepted by this mission, below), `deny.toml`, `xtask/src/selftest.rs`, `.github/workflows/ci.yml`, MIS-0054's Log (spike S7, the pinned remote-apis commit).

## Spikes

- **S1.** `tonic` 0.14.9 with `codegen`, `transport`, TLS through `ring`, with `tonic-prost` and `tokio` (`rt`, `net`, `time`, `macros`), builds in this workspace without `protoc`, without a build script of our own and without a copyleft licence, `cargo deny check` is clean with the bans of C1, and a hand-written `Grpc` client calls a hand-written server in a unit test. If it passes, the coder accepts DEC-0026 in its file (status `accepted`, one line of why: the recommendation is unchanged, `design/08` section 2, spike passed) and records it in the Log, as `work/README.md` allows. If it fails, stop.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | the crate, the messages, the bans and their fixtures, DEC-0026 accepted | spike S1; `cargo deny check` (or the CI step); `cargo xtask lint-selftest` lists the new fixtures; message round-trip tests of `crates/codebase-remote/tests/` |
| S2 | ActionCache, CAS and Capabilities calls, retries, errors, the secret | the fake-server tests of C3 for NOT_FOUND, missing, batching, retry, denied, unsupported, secret |
| S3 | ByteStream read and write with digest verification | the fake-server tests of C3 for streams, chunking, a corrupt blob |
| S4 | against bazel-remote in CI, documented | the `check` job green on the head, with its bazel-remote steps run; `docs/remote-cache.md`, `docs/cache.md`, `design/08` and `design/11` updated |

## Stop when

- The spike fails (tonic cannot be built without protoc, a copyleft licence enters, the hand-written client cannot be made to work): record the exact error and what was tried, set the mission `blocked`.
- bazel-remote refuses something the REAPI proto allows (a field it requires): record the exchange without any secret, adjust the client if it is a plain bug of ours, ask when it is a server limitation.
- A change is needed outside `touches`: record which file and why, and ask.

## Log

- 2026-12-05, thread (Sonnet, coder): S1 passed (tonic 0.14.9, `codegen`, `transport`, `tls-ring`, `tls-webpki-roots`, no protoc, `cargo deny check` and `lint-selftest` clean); DEC-0026 accepted in its file. One code commit instead of one per milestone (tests and code written together against the fake server). Beyond the letter: `cargo update -p pin-project-lite` (0.2.18 is yanked, deny failed on it), `tonic` with `server` and `router` as a dev-dependency of the fake server (adds axum to the dev graph only), `prost` wrapper list of `deny.toml` gains `codebase-remote`, `tonic-prost`, `tonic`. bazel-remote 2.5.0 is the newest release asset that exists under the `bazel-remote-<v>-linux-x86_64` name (2.6.x answered 404); its SHA-256 was computed from the download here. The sandbox refused to start the downloaded binary, so the `check` job is the first run against bazel-remote; the same round trip (`support::round_trip`) is run against the fake in `client.rs`. The ByteStream flag names of bazel-remote (`--host`, `--port`, `--grpc_port`) are from memory: if the job fails to start it, that is the first thing to look at.

- 2026-12-05, thread: ids moved from MIS-0068 to MIS-0069 (and NB-0121, MIS-0070 for the wiring) because the leftovers thread took MIS-0068 and NB-0120 on main first. Review valid (Sonnet, no blocking finding): `check (ubuntu-24.04)` run 47540143823 green, 2140 tests, `tests/bazel_remote.rs` ran and passed against bazel-remote 2.5.0 on its first run (flags `--host`, `--port`, `--grpc_port` right). Notes: NB-0121.
