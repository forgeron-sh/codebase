# The remote cache client

Codebase can talk to a REAPI v2 cache server to share task results between machines (DEC-0026, DEC-0027, `design/08` sections 2 and 3). The client is the crate `codebase-remote` (MIS-0069); `codebase run` uses it as a second level behind the local cache (MIS-0070), only when the machine's `config.toml` has a `[remote]` table.

## Turning it on: the machine's `[remote]` table

In `$CODEBASE_HOME/config.toml` (the file of `docs/resources.md`, with one reader). A repository can neither turn the remote on nor name a server: `[remote]` in `codebase.toml` or a layer is an unknown table.

```toml
[remote]
endpoint = "grpcs://cache.example.com:443"   # required: grpc:// or grpcs://, a host and a port, no path
instance = "main"                            # the REAPI instance name, default none
authorization_env = "CODEBASE_REMOTE_AUTH"   # the NAME of the variable that holds the authorization header
write = "trusted"                            # "trusted" (default) or "never"
trusted_refs = ["refs/heads/main"]           # the default; full ref names, on one line
```

The secret is never in the file: `authorization_env` names the variable that holds it (a variable that is named and not set turns the remote off for the run, with one line that names the variable). Strings are in double quotes with no escapes, and a `#` always starts a comment, so none may hold one. A value that is not understood is CBK-0537 (exit 2), as in `[cache]`.

The remote is used only while the local cache is: `--no-cache`, `--observe`, `[cache] enabled = false` and a repository that turns the cache off leave it out. `codebase run --no-remote` leaves it out for one run. `--cache` does not turn it on.

## What a run does with it

- **Reads, anywhere.** When the key of a task has no usable record in the local store, the remote is asked for it. A record that comes is written to the local store, each blob checked against its digest and the record against its key, and the lookup is made again: the restore is the one of a local hit, with the same checks and the same replay of the logs. A record that is wrong in any way (a corrupt or missing blob, a preimage that is not the key's, a size over the bounds of a record, a path the outputs do not cover) is a local miss with one line, and the task runs. A task restored this way is a `hit` in the run's JSON.
- **Writes, from a trusted ref only.** After a task ran, succeeded and was stored locally, its action, the blobs the server lacks and then its record are uploaded, the record last, so that a run cut in the middle never publishes a record whose blobs are not there. A task that hit, locally or remotely, uploads nothing. The run writes when `write = "trusted"`, the server accepts updates, and the ref of the run is in `trusted_refs`. The ref is, in GitHub Actions (`GITHUB_ACTIONS=true`), `GITHUB_REF`, and none when `GITHUB_EVENT_NAME` starts with `pull_request`; elsewhere the full name of the branch `HEAD` is on, and none when it is detached or the directory is not a repository. No ref is not trusted. The run says at its start `reading and writing` or `reading only` and why, and at its end `codebase: remote cache: N restored, M uploaded[, K failed]`.
- **A failure is never the run's.** The first answer that says the server cannot be used (unreachable after the retries, refused, not REAPI v2 with SHA-256) turns the remote off for the rest of the run, with one warning, so a dead server costs one timeout and not one per task; the exit code and the output of the tasks are those of a run with no remote. A write the server refuses ends the writes only. A wrong answer for one task costs that task's lookup and one line.

## Who really enforces "only trusted refs write" (DEC-0027)

The client policy keeps an honest run from writing from a pull request: it is a convention of this client, not a barrier, because whoever holds a read-write credential can write. What enforces it is the credential: give pull requests a read-only credential and give the read-write one only to the workflow that runs on the trusted ref. With bazel-remote, which has no per-ref rule (htpasswd, mTLS or LDAP, one at a time), that means two users, one of them allowed to read only. A server that decides from the OIDC claims of the run, with a namespace for each pull request, is the later server of `design/08` section 3.1. DEC-0027 is still `proposed`: the client follows its recommendation (trusted refs write), and its acceptance, for the client side only, is asked of the owner (MIS-0070).

```yaml
# Trusted workflow, on push to main: the read-write credential
- run: codebase run build test
  env:
    CODEBASE_REMOTE_AUTH: ${{ secrets.CODEBASE_REMOTE_RW }}
# Pull requests: the same machine file and a read-only credential in the same variable
```

Not done yet: pushing records that only exist in a local store (seeding the remote), a `cache` subcommand for the remote, per-task remote status in the JSON, compression, per-pull-request namespaces.

## The client: what it speaks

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
- The whole of one transfer is bounded, not only the wait for its first byte: the call's timeout plus the time its bytes need at 64 KiB per second, so a server that drips a byte at a time ends in a retryable failure (NB-0121 N1).
- A read cut in the middle is resumed from the bytes already written (a ByteStream read offset), within the retries. A call is made again, with a pause that doubles from 100 ms to 2 s, only on UNAVAILABLE, RESOURCE_EXHAUSTED and DEADLINE_EXCEEDED, three times by default; a refusal (UNAUTHENTICATED, PERMISSION_DENIED) is not retried.
- Every error is soft (`Error::soft`): a remote failure is a reason to go on locally, never to fail a build.

## A server to test against: bazel-remote

bazel-remote (Apache-2.0) keys by SHA-256 and is the server the client is tested against. The `check` job of `.github/workflows/ci.yml` downloads the asset of v2.5.0, checks its SHA-256 against the value written in the workflow (the project publishes no checksum file: the value was computed from the asset when the tag was chosen, so it detects a change of the asset, not a first substitution), starts it on the loopback and runs `crates/codebase-remote/tests/bazel_remote.rs` against it:

```text
bazel-remote --dir <empty dir> --max_size 1 --host 127.0.0.1 --port 18080 --grpc_port 19092
CODEBASE_BAZEL_REMOTE=127.0.0.1:19092 cargo test -p codebase-remote --test bazel_remote -- --include-ignored
```

For a real deployment, bazel-remote authenticates with htpasswd, mTLS or LDAP, one at a time, and cannot say "only the default branch may write": that is the gap a server of our own would fill later (above).

## Limits

- No compression, no `GetTree`, no remote execution.
- A server that needs a digest function other than SHA-256 is refused (`Unsupported`).
- The client owns a current-thread runtime and blocks the thread of its caller: call it from a thread that is not itself in an async runtime.
