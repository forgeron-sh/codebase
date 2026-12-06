# MIS-0070 review (reviewer)

**Verdict: valid.** No blocking finding. Head `187eb643e1524a070d2652587ba4809d4d21839c`.

## CI

Run `ci` 47543580104 on that sha: `check (ubuntu-24.04)` (job 145747156379) completed `success`; its steps "Start bazel-remote", "Test the REAPI client against bazel-remote", "Test codebase run against bazel-remote" (`remote_run`, `--include-ignored`) and "Tests" are all `success`, so `remote_run` ran and was not skipped. The run's overall conclusion is `success`. I did not read per-test counts from the job log.

## New tests, run here

- `cargo test -p codebase --bin codebase run::remote`: 8 passed.
- `cargo test -p codebase-broker --test config`: 10 passed.
- `cargo test -p codebase-remote --test client`: 18 passed (including the drip test).
- `CODEBASE_BAZEL_REMOTE=127.0.0.1:19092 cargo test -p codebase --test remote_run -- --include-ignored` against bazel-remote 2.5.0 (sha256 checked): 2 passed.

## Milestones

| Id | Covering check, read | Holds |
| --- | --- | --- |
| R0 | `a_stream_that_drips_is_cut_by_the_deadline_of_the_whole_read` (client.rs); `transfer_deadline` in `codebase-remote/src/lib.rs` | yes |
| R1 | `the_remote_table_has_defaults_and_is_strict` (broker); `the_policy_follows_the_ref` (push main, other branch, tag, `pull_request`, detached); `--no-remote` in `remote_run` | yes |
| R2 | `a_pushed_record_is_pulled_into_another_store_and_found_there`, `what_the_remote_gets_wrong_is_a_local_miss_with_one_line`, `a_record_over_the_bounds_is_refused_before_anything_is_downloaded` | yes |
| R3 | `a_run_that_may_not_write_asks_for_nothing_to_upload`, `the_record_is_never_published_after_a_failed_blob_upload`, `the_first_unusable_answer_ends_the_remote_for_the_run`, `the_authorization_is_read_from_the_environment_and_never_printed` | yes |
| R4 | `check` green with `remote_run` run; docs of C6 present (`remote-cache`, `cache`, `resources`, `cli`, `ci`, design 08 and 11) | yes |

## Constraints C0 to C6 against the diff

- C0: held (deadline = timeout + size at 64 KiB/s; test in client.rs).
- C1: `[remote]` is read only by `codebase-broker::Config` (`load_for_remote`); the secret is only an env var name; a `[remote]` in `codebase.toml` stays an unknown table (no repository-side reader added). The remote is off with `--no-remote`, with `cache_home`, with no table, and when the local cache is off (`remote_level` is called from `cache_for`, after the cache decision). An unset `authorization_env` turns it off with one line naming the variable (tried, below).
- C2: every pull goes `put_bytes`/`put_reader`, a digest equality check, `put_record`, then the ordinary `Store::find`. Held by the hostile cases below.
- C3: policy computed once in `remote_level`; record uploaded last (`upload`, `update` after the blobs); a hit uploads nothing (push is only on the stored-miss path). Held.
- C4: soft failure, the breaker, the end line, and no change to the JSON or the `cache` status. Held. Note one deviation of wording, see N2.
- C5: tests exist as listed; `corpus.yml` has no `[remote]` (grep, no match).
- C6: documented. DEC-0027 is untouched and still `proposed`; `docs/remote-cache.md` and `design/08` say it is proposed and the owner is asked. No document claims it is accepted.

## Rules and scope

- Every touched file is inside `touches`. `work/decisions/` and `deny.toml` unchanged. The mission file changed only from `ready` to `review` plus the Log line (its contract commit `c6d5cb8` predates the code).
- Dependencies: the only change is `codebase` depending on `codebase-remote` (workspace entry, `Cargo.lock` +1 line); no new external crate, no version or licence change.
- Commit order: contract, N1 fix with its test, broker config with its tests, run level with its tests, docs. Tests are alongside the code. No assertion weakened or skipped that I can see; no test fixed after its commit is named in the report.
- No `unwrap`, `expect` or indexing seen in the library code of `run/remote.rs`; no real secret in the diff.

## What I tried to break (scratch repo and homes in /tmp/rv, outside the repository)

Real bazel-remote 2.5.0, real `target/debug/codebase`, `authorization_env = "RVAUTH"` set to `Bearer SECRET-zzz-12345`, then every output (stdout, stderr, the scratch homes, `.git`) grepped for `SECRET-zzz`: zero hits.

Upload policy (count of files in the server's `ac.v2` before and after):
- `git checkout -b topic`, `GITHUB_ACTIONS=false`: line `reading only: refs/heads/topic is not in trusted_refs`, task ran, nothing uploaded.
- `GITHUB_ACTIONS=true GITHUB_EVENT_NAME=pull_request GITHUB_REF=refs/heads/main`: `reading only: this run is on no trusted ref`, nothing uploaded (count 1 before and after).
- Detached `HEAD`: reading only, nothing uploaded.
- `GITHUB_ACTIONS=true GITHUB_EVENT_NAME=push GITHUB_REF=refs/heads/main`: `reading and writing`, `0 restored, 1 uploaded`, count 1 to 2.

Hostile records, tampered through bazel-remote's HTTP `/ac/<hash>` and its data dir, then a run in a fresh empty home (reading only, branch `topic`):
- A record published under another task's action digest: CBK-0606 "preimage is not the one of its key: it was removed; the task runs"; task ran, output correct, exit 0.
- A genuine record with an output path rewritten to `../ab.txt`: CBK-0607 "not a path a restore may write", removed, task ran; nothing created outside `packages/a/out`.
- A genuine record plus an output symlink `packages/a/out/l` to `/etc/passwd`, and another to `../../../x`: both refused (CBK-0607 "points outside the project"), removed, task ran, no link created.
- A blob made empty on the server's disk (bazel-remote then no longer served it): "a blob it names is missing; the task runs", counted `1 failed`, exit 0, correct output. I did not manage a case where the server serves wrong bytes under the right name; that path is covered only by the fake in `what_the_remote_gets_wrong_is_a_local_miss_with_one_line` (`lie`).
- Server down (`grpc://127.0.0.1:1`): one warning, 0.7 s, `0 restored, 0 uploaded, 1 failed`, exit 0, same output as with no remote.
- `RVAUTH` unset: remote off, one line naming the variable, run fine.

In every case the run exited 0 with the files of a local run, nothing was written outside the repository, and the authorization value appeared nowhere.

## Findings

None blocking.

## Notebook candidates

- N1. `run/cache.rs` / `remote.rs` `pull`: `restored` is incremented as soon as the record is written to the local store, before the local `find` accepts it. In the wrong-key, `../` and symlink cases above the task ran yet the end line said `1 restored, 0 uploaded` next to the CBK-0606/0607 warning. The counter and the line are misleading; count after the second `find` returns a hit.
- N2. The warning wording differs from the contract's C4 text (`the remote cache <what>; the rest of the run uses the local cache only; see ...`): the actual line reads `the remote cache is off for the rest of this run, which uses the local cache only: <error>; see ...`. The report states it; same meaning.
- N3. The run after an unreachable server prints a plain `tcp connect error` with no endpoint; the user cannot tell which `[remote]` endpoint failed. Name the endpoint (not the credential).
- N4. `fill` checks `store.blob_file(&digest).is_none() && !is_digest(&digest)` only for blobs that are not already local; a local blob with a lying size is not re-verified there (the later `find` does). Harmless, but the order reads oddly.
- N5. `Level::push` asks `capabilities` lazily on the first push, so a `reading only` run costs no call but a `reading and writing` run on a server that refuses updates says so only after the first task ran; fine, but the start line says `reading and writing` meanwhile.
- N6. Per-test counts of the `check` job were not read; the report could cite them.
