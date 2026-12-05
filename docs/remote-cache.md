# The remote cache client

Codebase can talk to a REAPI v2 cache server to share task results between machines (DEC-0026, `design/08` sections 2 and 3). **What exists today is the client**, the crate `codebase-remote` (MIS-0069): it is tested and not yet used by `codebase run`, so nothing in a run changes. Using it from a run, its configuration and the rule that only trusted refs write are the next mission (MIS-0070).

## What it speaks

REAPI v2 over gRPC, digest function SHA-256 only, no compression:

| Service | Calls used |
| --- | --- |
| `Capabilities` | `GetCapabilities`, once per connection: the server must list SHA-256 for its cache and speak API 2.x; the batch limit is read (4 MiB at most, 3 MiB when the server says nothing) |
| `ActionCache` | `GetActionResult` (NOT_FOUND is "no result"), `UpdateActionResult` (refused locally when the server says its action cache is read only) |
| `ContentAddressableStorage` | `FindMissingBlobs` (by 1000), `BatchUpdateBlobs` and `BatchReadBlobs` under the batch limit |
| `ByteStream` | `Read` (resource `[instance/]blobs/<hash>/<size>`) and `Write` (`[instance/]uploads/<uuid>/blobs/<hash>/<size>`, chunks of 1 MiB) for the blobs over the batch limit |

Not used: `GetTree` (an output directory is a `Tree` blob read from the CAS), `Execution`, the Remote Asset API, compression.

The record is the one of the local store (`docs/cache.md`): an `ActionResult` whose outputs are blobs of the CAS, under the digest of the `Action` of the task key (DEC-0054). Before it records a result a client uploads the `Action`, its `Command`, the input root and the blobs the result names; the server may refuse a result whose blobs are missing.

## Endpoints

`grpc://host:port` is plain text: use it for a loopback or a private network. `grpcs://host:port` is TLS with the web PKI roots (rustls, `ring`). Nothing else is accepted, and a path or credentials in the address are refused. The `authorization` header, when given, is sent as a sensitive value and never printed, in an error or a debug line.

## The remote is never trusted, and never required

- Every byte read is hashed as it arrives and compared to the digest asked for; a blob that does not match, that is longer than its digest or than the limit the caller gave, or a record that does not decode, is `Corrupt`. The caller writes to a temporary file and keeps it only when the call returns `Ok`.
- A blob uploaded from memory is hashed before any call: bytes that are not their digest are refused locally.
- A read cut in the middle is resumed from the bytes already written (a ByteStream read offset), within the retries. A call is made again, with a pause that doubles from 100 ms to 2 s, only on UNAVAILABLE, RESOURCE_EXHAUSTED and DEADLINE_EXCEEDED, three times by default; a refusal (UNAUTHENTICATED, PERMISSION_DENIED) is not retried.
- Every error is soft (`Error::soft`): a remote failure is a reason to go on locally, never to fail a build.

## A server to test against: bazel-remote

bazel-remote (Apache-2.0) keys by SHA-256 and is the server the client is tested against. The `check` job of `.github/workflows/ci.yml` downloads the asset of v2.5.0, checks its SHA-256 against the value written in the workflow (the project publishes no checksum file: the value was computed from the asset when the tag was chosen, so it detects a change of the asset, not a first substitution), starts it on the loopback and runs `crates/codebase-remote/tests/bazel_remote.rs` against it:

```text
bazel-remote --dir <empty dir> --max_size 1 --host 127.0.0.1 --port 18080 --grpc_port 19092
CODEBASE_BAZEL_REMOTE=127.0.0.1:19092 cargo test -p codebase-remote --test bazel_remote -- --include-ignored
```

For a real deployment, bazel-remote authenticates with htpasswd, mTLS or LDAP, one at a time, and cannot say "only the default branch may write": that is the gap a server of our own would fill later (DEC-0027, still proposed).

## Limits

- No compression, no `GetTree`, no remote execution.
- A server that needs a digest function other than SHA-256 is refused (`Unsupported`).
- The client owns a current-thread runtime and blocks the thread of its caller: call it from a thread that is not itself in an async runtime.
