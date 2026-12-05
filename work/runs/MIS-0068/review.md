# MIS-0068 review (reviewer)

**Verdict: valid.** No blocking finding. Reviewed sha `672622e` (branch `claude/project-thread-piwg87`, PR 75).

Blocking findings: none. The three findings to read first are N1 to N3 under "Notebook candidates" (a stalled read is not bounded by the timeout, the byte-for-byte message round trip of C3 was not written, the `h2`/`hyper` bans of C1 are absent).

## CI

Run 47540143823, job `check (ubuntu-24.04)` (id 145736435998), sha `672622e`: success. 2140 tests run, 2140 passed, 12 skipped (nextest). The new steps ran for the first time and passed: `Start bazel-remote` (hash check, start, the 19092 port answered) and `Test the REAPI client against bazel-remote`. The log shows `tests/bazel_remote.rs`, `running 1 test`, `a_record_and_its_blobs_make_the_round_trip_through_bazel_remote ... ok` (0.27 s, not ignored, 1 passed). So the client really ran and passed against bazel-remote 2.5.0 (flags `--host --port --grpc_port` were right). `codebase-remote::client` passed in the Tests step too (17 tests).

## New tests, run here

`cargo test -p codebase-remote`: `client.rs` 17 passed; `bazel_remote.rs` 1 ignored (as designed, no `CODEBASE_BAZEL_REMOTE`); 0 failed.

## Milestones

| Id | Covering check | Verdict |
| --- | --- | --- |
| S1 | `deny.toml` bans + `xtask/src/selftest.rs` fixtures (`tonic-*`, `tokio-*`, `remote-*`), `cargo deny` and `lint-selftest` green in `check`; DEC-0026 `accepted` with its reason; hand-written client against hand-written server in `client.rs`. Missing: the byte-for-byte message round-trip test (N2), the `h2`/`hyper` bans and a `tonic-prost` fixture (N3) | true, with gaps N2, N3 |
| S2 | `client.rs`: `an_unknown_action_is_none_and_a_written_one_comes_back`, `find_missing_...`, `blobs_over_the_batch_limit_...`, `unavailable_twice_then_success_is_retried`, `unavailable_forever_...`, `a_refusal_is_not_retried`, `a_server_without_sha256_or_without_api_2_is_unsupported`, `the_secret_is_sent_and_never_printed` | true |
| S3 | `a_stream_of_several_chunks_...`, `bytes_that_do_not_match_the_digest_are_corrupt_on_a_stream_and_in_a_batch`, `a_blob_larger_than_allowed_or_than_its_digest_is_refused`, `a_read_cut_in_the_middle_is_resumed_...` | true |
| S4 | `check` green on the head with the bazel-remote steps run (above); `docs/remote-cache.md`, `docs/cache.md`, `design/08`, `design/11` updated and match the code | true |

Touches: every changed file is inside `touches` (the mission file only gets `status` and its Log). No decision or contract edited other than DEC-0026 acceptance and the mission status/log, both allowed. No `examples/` change. Dependencies exact (`=`), `default-features = false`; no copyleft (`cargo deny` green). No secret in the diff. Tests were not committed before the code (one commit, declared in the report): not a rule of `AGENTS.md`. `unsafe`, `unwrap`, `expect`, `panic`, indexing: none in `src/` (read in full).

## What I tried to break

Invariant: "the remote is never trusted and never required". From `/tmp/scratch/hostile` (outside the repo), a copy of `tests/support` with a slow-drip `ByteStream.Read` and a byte counter on `Write`, against the real crate:

- Wrong bytes on `Read` and `BatchReadBlobs`, blob longer than its digest, over `max`: already covered by the repo tests; code read confirms `Corrupt`, no unbounded buffer (batch answers are capped by tonic's 4 MiB decode limit; stream is checked chunk by chunk).
- Upload reader giving 5 MiB for a 10-byte digest: `Err(Corrupt)`, but the whole 5 MiB had been sent (server got 5242880 bytes). Reader of 3 bytes: `Err(Corrupt)`. Infinite reader (`io::repeat`): stopped by the timeout after 3.0 s with `Failed(1, "Timeout expired")`, 51 MB sent. No hang, no retry duplication (each attempt a fresh upload name, batches and `UpdateActionResult` are idempotent).
- Secret: `Debug` of `Config` and `Remote` print `authorization: Some(***)`; the connect error `Display`/`Debug` carry no secret. Endpoint with credentials or a path is refused; an empty host is refused.
- **A server that sends headers then 1 byte per second** for a 12-byte blob with `timeout = 2 s`, `retries = 0`: `download_blob` returned `Ok` after 12.0 s. The per-call timeout does not bound a streaming read once the headers have arrived, so a hostile or sick server can hold a build thread for as long as it likes (bounded only by the blob size times the drip interval). The bytes stay verified, so nothing is corrupted. See N1.

## Notebook candidates

- **N1 (fix before MIS-0069 wires it). The timeout does not cover a stalled stream.** `crates/codebase-remote/src/lib.rs`, `read_from` (about line 580): the `message().await` loop has no per-message or total deadline; `Request::set_timeout` and `Endpoint::timeout` only guard the arrival of the response headers. Repro above. Wrap each `stream.message()` (or the whole read) in `tokio::time::timeout`, counted as `Unavailable`. C2 says "each call has `timeout`"; I did not make it blocking because no milestone line names it, but a remote that can hang a run is the opposite of "never required".
- **N2. No message round-trip test.** C3 last bullet and the S1 check name "message round-trip tests ... byte for byte against the encodings that `codebase-cache` already tests". `src/proto.rs` has no tests and `tests/client.rs` has none by that name. The field numbers are in practice proven by the green bazel-remote run, but the named check is absent.
- **N3. Bans.** C1 asks that `h2` and `hyper` be wrapped by `codebase-remote` only; `deny.toml` lists them only as wrappers of `tokio` and bans neither. The `tonic-prost` ban has no failing fixture in `selftest.rs` ("each ban has its failing fixture").
- **N4. `upload_stream` takes `&dyn Fn() -> io::Result<Box<dyn Read + Send>>`, not `&mut dyn Read`** as C2 says (a sound choice: it allows retries), and `Config` gains a `backoff` field. Neither deviation is in the report.
- **N5. Upload reads past the digest size.** `write_once` keeps reading and sending until EOF, so a reader longer than its digest is sent in full before `Corrupt`; stop at `size_bytes + 1`.
- **N6. Config edges.** `grpc://host` (no port) and `grpc://127.0.0.1:1?x=...` (a query) are accepted although the doc says `host:port` only; `pause` computes `*pause * 2` on a `Duration` that the caller sets (a huge `backoff` sleeps forever, and a value near the `Duration` limit would overflow-panic); `Config.authorization` over `grpc://` goes in clear text to any host (documented for `grpc://`, but a refusal for a non-private address could be considered in MIS-0069).
- **N7. `Error::Io` and `Config` are extra variants** beyond the five of C2; fine, all soft. `get_action_result` maps a NOT_FOUND from the server through `Failed(5, _)`: works, but would read better as a typed variant.
- **N8. The bazel-remote hash is computed, not published** (documented as such in `docs/remote-cache.md`); the job downloads from GitHub releases on every run.
