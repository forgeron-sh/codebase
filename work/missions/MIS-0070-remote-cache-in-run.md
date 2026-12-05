+++
id = "MIS-0070"
title = "`codebase run` reads and writes a remote REAPI cache behind the local one, writes only from a trusted ref, and never fails because of it"
initiative = "INI-0006"
status = "done"
depends_on = ["MIS-0069", "MIS-0061", "MIS-0067"]
decided = ["DEC-0026", "DEC-0054", "DEC-0060", "DEC-0061", "DEC-0066", "DEC-0065"]
touches = ["crates/codebase-remote/", "crates/codebase-broker/", "crates/codebase-cache/", "crates/codebase/", "Cargo.toml", "Cargo.lock", "deny.toml", ".github/workflows/ci.yml", "docs/remote-cache.md", "docs/cache.md", "docs/resources.md", "docs/cli.md", "docs/ci.md", "design/08-remote-cache-and-ci.md", "design/11-architecture-and-codebase.md", "work/decisions/DEC-0027-who-writes-the-shared-cache.md", "work/initiatives/INI-0006-remote-cache-and-ci.md", "work/notebook/", "work/runs/MIS-0070/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

`codebase run` uses the remote cache of `codebase-remote` (MIS-0069) as a second level behind the local store: on a local miss it asks the remote, fills the local store from a remote hit and restores it as any local hit; after a miss that succeeded and was stored locally, it uploads the record and its blobs, but only from a trusted ref. A remote that is down, slow, refusing or lying costs the run a warning, never a failure and never a wrong result.

## Why

INI-0006: share task results between CI and developer machines. The client exists and is proven against bazel-remote (MIS-0069); nothing calls it. Reads are safe anywhere because every byte is verified against its digest and the record against its key (`Store::find` checks that the preimage hashes to the key); writes are the risk (a pull request poisoning the cache that `main` reads), which is why `design/08` section 3 and DEC-0027 reserve them to trusted refs.

## Constraints

### C0. First, NB-0121 N1

`Remote::download_blob` and `upload_stream` bound the whole transfer of one attempt, not only the wait for the headers: deadline = `timeout` plus the blob's size at a minimum rate of 64 KiB per second. A stream that sends a byte a second ends in `Error::Unavailable` (so it is retried within `retries`, then soft). Test on the fake server: a slow stream of 12 bytes with a 2 s timeout fails in under 5 s (the sleep is injectable, no test waits for real long). The other items of NB-0121 are not part of this mission.

### C1. Configuration: the machine's, never the repository's

- A `[remote]` table in `$CODEBASE_HOME/config.toml`, read by `codebase-broker`'s `Config` (the one reader of the file) with the same strictness as `[cache]` (a duplicate, a key it does not read, a bad value is CBK-0537, exit 2). Keys: `endpoint = "grpc://host:port"` or `"grpcs://host:port"` (required; anything else is an error), `instance = "<name>"` (default empty), `authorization_env = "<NAME>"` (the name of the environment variable that holds the value of the `authorization` header: **no secret is ever read from the file**), `write = "trusted"` or `"never"` (default `"trusted"`), `trusted_refs = ["refs/heads/main", ...]` (default `["refs/heads/main"]`), `timeout = "<n>s"` is not a key: the client defaults are used.
- A repository (`codebase.toml` or a layer) cannot configure, enable or disable the remote: a `[remote]` table there is an unknown table, as today. The remote is off when there is no `[remote]` table in the machine file, when the local cache is off for the run (`--no-cache`, `--observe`, the repository or the machine turns it off, no home), and with `--no-remote` (a new flag of `codebase run`; `--cache` does not turn the remote on by itself).
- `--cache` and `--no-cache` still decide the local cache without reading the file; a run that reads the file only for `[remote]` (a flag decided the local cache) is an error only if the file has a `[remote]` table that is not understood, as `load_for_cache` does for `[cache]`.
- `authorization_env` names a variable that is not set or is empty: the remote is off for the run with one line saying which variable (never its value).

### C2. Reads, anywhere

When a task's key has no usable local record (`Found::Miss`; a `Found::Bad` is a local miss as today and the remote is asked too): ask `get_action_result` with `action_for_key(&key).action_digest`. On a hit: for each blob `blobs_named` lists that the local store does not hold, download it (`read_blobs` for the small ones, `download_blob` into a temporary for the others, at most the bounds of a record), store it by `put_reader`/`put_bytes` and check that the digest it gets is the one named; then `put_record`; then run the same local lookup again: the restore is exactly the one of a local hit (same checks, same logs replay), and a record that does not verify (`Store::find` says `Bad`) is a miss and is removed. Nothing is restored from the remote without having been through the local store and `Store::find`.

The remote record may be anything: a corrupt blob, a record whose preimage is not the key's, a size that lies, an enormous blob (refused by the bounds), a record naming a path outside the outputs (refused by `restore::plan`). Each ends as a local miss with one warning line (not an error).

### C3. Writes, only from a trusted ref

After a task's record was stored locally (`put_record` succeeded) and the write policy allows it: upload the Action parts (`action_for_key`: the key blob, the directories, the command, the action), `find_missing` over every blob the record names, upload the missing ones (`upload_blobs` for the small, `upload_stream` from the local blob for the large), then `update_action_result` last. A record whose upload failed halfway is never published (the result is written last). A task that hit (locally or remotely) uploads nothing. The write policy is true when all of these hold: `write = "trusted"`, the capabilities of the server say the action cache can be updated, and the ref of the run is in `trusted_refs`. The ref of the run is, when `GITHUB_ACTIONS=true`: `GITHUB_REF`, and none when `GITHUB_EVENT_NAME` starts with `pull_request`; otherwise the full name of the branch `HEAD` is on (`git symbolic-ref -q HEAD`; none when detached or not a repository). No ref is not trusted. The policy is computed once, when the run starts, and is said once (`codebase: remote cache: reading and writing` or `reading only (ref ...)`; an untrusted ref is named, with no other detail).

DEC-0027 (who writes the shared cache) is followed by this mission for the client side only, as its recommendation says (the mission could not edit the decision's file: the owner accepts it, for the client side only): trusted refs decide who writes; server-enforced authorization (OIDC claims, per-PR namespaces) is the later server of `design/08` section 3.1, and until then the server credentials (a read-only user for everyone, a read-write one given to the trusted workflow only) are what enforces it; the client policy keeps an honest run from writing. This is written in the decision's file and in `docs/remote-cache.md`.

### C4. Soft failure

Every `codebase_remote::Error` is soft. The first failure that is `Unavailable`, `Denied` or `Unsupported` turns the remote off for the rest of the run (so a dead server costs one timeout, not one per task) with one line on standard error: `codebase: warning: the remote cache <what>; the rest of the run uses the local cache only; see docs/remote-cache.md`. A `Corrupt` or `Failed` answer for one task is a local miss for that task and one line; it does not turn the remote off. Display strings never contain the authorization value. The exit code and the output of the tasks are the same with the remote down as with the remote off. At the end of a run that used the remote, one line: `codebase: remote cache: N restored, M uploaded` (and `, K failed` when some did). The JSON of `--json` and the `cache` status of a task do not change in this mission (a restored-from-remote task is a `hit`).

### C5. Tested

- Logic tests in `crates/codebase`, over a trait (`Backend`) that `codebase_remote::Remote` implements and an in-memory fake implements: remote hit restores the same files and logs as a local hit and leaves the record in the local store; a second run after it is a local hit that asks nothing; miss then upload on a trusted ref and no upload on an untrusted ref, on `pull_request` and on a detached `HEAD`; a task that hit uploads nothing; the result of a record is written last (a fake that fails the blob upload leaves no action result); the first `Unavailable` turns the remote off for the rest of the run and the run's exit code and outputs are those of a run with no remote; a corrupt blob, a lying record and a missing blob are local misses with a line; the secret is in no line of output.
- Config tests in `crates/codebase-broker`: each key, the defaults, each error with its key and line.
- `crates/codebase/tests/remote_run.rs`: the whole path against bazel-remote, **ignored unless** `CODEBASE_BAZEL_REMOTE` names its `host:port`: two homes and two repositories with the same contract (a "CI" run on `main` with `write = "trusted"` uploads; a "developer" run in the other home restores it from the remote with no task run; a run on another branch uploads nothing and a run with `--no-remote` does not ask). The `check` job of `ci.yml` runs it right after the client test, against the same bazel-remote (`cargo test -p codebase --test remote_run --locked -- --include-ignored`).
- The differential corpus (`corpus.yml`, weekly) is not changed by this mission and the remote is off in it (it has no `[remote]`): its 0 false hit stays; the reviewer reads that `corpus.yml` sets no `[remote]`.

### C6. Documented

`docs/remote-cache.md` (the `[remote]` keys, the ref policy and its CI recipe with a read-only credential for pull requests and a read-write one for the trusted workflow, the soft-failure lines, what is not done: pushing records that already exist locally, compression, per-PR namespaces), `docs/cache.md` (the second level, one section), `docs/resources.md` (the table in `config.toml`), `docs/cli.md` (`--no-remote`), `docs/ci.md` (the recipe), `design/08` (what is built and what is next), `design/11` (the dependency `codebase` to `codebase-remote`).

## Out of scope

Pushing records that exist only locally ("seed the remote from my store"), a `cache` subcommand for the remote, per-task remote status in the JSON, compression, sharding, the OIDC-aware server, per-PR namespaces, the other items of NB-0121 (N2 to N8), and any change of the key.

## Context

`design/08-remote-cache-and-ci.md` sections 2 and 3, `docs/remote-cache.md`, `crates/codebase-remote/src/lib.rs`, `crates/codebase/src/run/cache.rs` (`restore`, `store_if_pending`), `crates/codebase/src/run/mod.rs` (`cache_for`), `crates/codebase-broker/src/config.rs`, `crates/codebase-cache/src/store.rs` (`find`, `put_record`, `blobs_named`; gains `blob_file`, the path of a blob the store holds), `record::action_for_key`, `crates/codebase-vcs/src/worktree.rs` (`head_branch`), MIS-0069 and its Log, NB-0121, DEC-0027.

## Spikes

None. DEC-0027 stays `proposed` in its file; the client follows its recommendation (C3) and the owner is asked to accept it for the client side.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| R0 | the whole-transfer deadline (NB-0121 N1) | the slow-stream test in `crates/codebase-remote/tests/client.rs` |
| R1 | `[remote]` in the machine configuration, `--no-remote`, the write policy from the ref | broker config tests; the policy tests of C5 (trusted, untrusted, `pull_request`, detached) |
| R2 | reads: a remote hit fills the local store and restores; every refusal is a local miss with a line | the logic tests of C5 for hit, corrupt, lying, missing |
| R3 | writes from a trusted ref only, the record last; the first hard failure turns the remote off | the logic tests of C5 for upload, no upload, record last, breaker, same output as no remote |
| R4 | proven against bazel-remote in CI, documented | `check` green on the head with `remote_run` run (not skipped); the docs of C6 |

## Stop when

- The local lookup cannot be made to restore a record that was filled from the remote without a change to the key or to `Store` semantics: record what, and ask.
- bazel-remote refuses an `ActionResult` or a blob that the client sent in MIS-0069's test: record the exchange (no secret), fix the client if it is ours, ask if it is a server limit.
- A change is needed outside `touches` (the JSON schema of a task's cache result, for example): record which file and why, and ask.

## Log

- 2026-12-05, thread (Sonnet, coder): R0 to R4 done, report in `work/runs/MIS-0070/report.md`. NB-0121 N1 fixed first (deadline for the whole transfer). `remote_run` passes against bazel-remote 2.5.0 here (the sandbox started it). Beyond the letter: `Store::blob_file` and `ActionParts::blobs` in `codebase-cache` (its path was added to `touches` in the contract commit, before any code). DEC-0027 could not be accepted by the mission (auto mode refused the edit of the decision file): it stays `proposed`, the client follows its recommendation, and the acceptance is asked of the owner.

- 2026-12-05, review valid (Sonnet, no blocking finding): `check (ubuntu-24.04)` run 47543580104 green with `remote_run` run against bazel-remote. Notes: NB-0122. Post-merge: none. DEC-0027 accepted by the owner for the client side (card, 2026-12-05), file edited after the review.
