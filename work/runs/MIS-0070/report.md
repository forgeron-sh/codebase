# MIS-0070 report (coder)

## What was built

- **R0, NB-0121 N1.** `Remote::download_blob` and `upload_stream` bound one attempt as a whole: the call timeout plus the blob's size at 64 KiB per second (`transfer_deadline`). A stream that drips a byte per second now ends in `Unavailable` and goes through the retries. Test: `a_stream_that_drips_is_cut_by_the_deadline_of_the_whole_read` (fake server gains `drip_read`).
- **R1.** `[remote]` in the machine's `config.toml`, read by `codebase-broker::Config` (`endpoint`, `instance`, `authorization_env`, `write`, `trusted_refs`), CBK-0537 on any error, `Config::remote()`, `Config::load_for_remote`. `codebase run --no-remote`. The write policy (`run/remote.rs`: `current_ref`, `trust`).
- **R2, R3.** `crates/codebase/src/run/remote.rs`: a `Backend` trait (implemented by `codebase_remote::Remote`, and by a fake in the unit tests) and a `Level` that pulls on a local miss (blobs by batch or by stream into the store, then `put_record`, then the ordinary local `find`), pushes after a stored miss (action blobs, missing blobs, record last), and turns itself off on the first unusable answer. Wired in `run/cache.rs` (`restore`, `store_if_pending`, `finish`) and `run/mod.rs` (`remote_level`). `Store::blob_file` and `ActionParts::blobs` added to `codebase-cache`.
- **R4.** `crates/codebase/tests/remote_run.rs` against a real bazel-remote (ignored without `CODEBASE_BAZEL_REMOTE`), and a step in the `check` job of `ci.yml`. Run here against bazel-remote 2.5.0 (the sandbox did start it this time): passes.

## Milestones and checks

| Id | Check | Result |
| --- | --- | --- |
| R0 | slow-stream test in `crates/codebase-remote/tests/client.rs` | passes (18 tests of the crate) |
| R1 | `the_remote_table_has_defaults_and_is_strict` (broker), `the_policy_follows_the_ref` | pass |
| R2 | `a_pushed_record_is_pulled_into_another_store_and_found_there`, `what_the_remote_gets_wrong_is_a_local_miss_with_one_line`, `a_record_over_the_bounds_is_refused_before_anything_is_downloaded` | pass |
| R3 | `a_run_that_may_not_write_asks_for_nothing_to_upload`, `the_record_is_never_published_after_a_failed_blob_upload`, `the_first_unusable_answer_ends_the_remote_for_the_run`, `the_authorization_is_read_from_the_environment_and_never_printed` | pass |
| R4 | `remote_run` against bazel-remote (CI step); docs | passes locally; CI to confirm |

Targeted runs here: `codebase-remote`, `codebase-broker`, `codebase-cache`, `codebase` unit tests of `run::remote`, and the `cache_run`, `run_cli`, `cache_summarize` integration tests. `cargo fmt` and `cargo clippy --workspace --all-targets --locked -D warnings` clean. The workspace tests are the gate's.

## Where the contract left room

- A `Found::Bad` local record is also looked up remotely (the contract says so).
- Blobs of at most 1 MiB are read with `BatchReadBlobs`, the others by ByteStream into a file of the store's `tmp/` and then `put_reader`; a server whose batch limit is lower falls back to ByteStream for them.
- The `Error` display already says "the remote cache ...", so warnings read `codebase: warning: <what>: <error>; see docs/remote-cache.md`. No new CBK code (the run's lines have none, as the lock line).
- A write the server refuses (`Denied`) ends the writes, not the reads; `Unsupported`, `Unavailable`, `Config` end the level for the run.

## What I could not do

- **DEC-0027 is still `proposed`.** Auto mode refused my edit of the decision's file (twice), so I did not accept it as the contract's C3 said. The code follows its recommendation for the client side; the contract, `docs/remote-cache.md` and `design/08` say that acceptance is asked of the owner. The orchestrator asks him.
- The corpus (`corpus.yml`) was not run: it has no `[remote]` and the code path is off without one (checked by reading, and `cache_run` passes).
