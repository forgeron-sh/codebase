+++
id = "DEC-0061"
title = "The local task store: `$CODEBASE_HOME/cache`, content-addressed blobs, records written last, every restored blob verified, least recently used records evicted, no database"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0004", "MIS-0055", "MIS-0056", "MIS-0057", "design/06"]
+++

## Context

DEC-0023 (accepted) puts the store on the machine, shared by every repository and worktree of the user; agents run many worktrees at once, and a task built in one should be a hit in the next. `design/06` §5 sketches the layout, with `meta/stats.sqlite` for durations, hit rates and last access, and verification sampled at 1 % locally. DEC-0054 makes the record a REAPI `ActionResult` whose `ExecutedActionMetadata` carries the durations. What was built since: the tool store under `$CODEBASE_HOME/tools` with temporary names, renames, per-tool file locks through `std` (`docs/store.md`), the resource broker under `$CODEBASE_HOME/locks/slots` (`docs/resources.md`), and `$CODEBASE_HOME/cache/releases` for answers of release APIs.

## Options

Layout: a. `design/06` §5 at the root of the home; b. the same tree under `$CODEBASE_HOME/cache/`, next to `cache/releases`.

Metadata: a. SQLite (`rusqlite`, a C library bundled); b. no database: the record's modification time is its last use, durations are in the record, counters are small files.

Verification on restore: a. sampled (1 %); b. every restored blob.

Eviction: a. size only, oldest records first; b. least recently used records, then the blobs no kept record reaches (mark and sweep), under an exclusive lock; c. never, by hand only.

## Choice

Layout b, metadata b, verification b, eviction b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **Layout.**
   ```text
   $CODEBASE_HOME/cache/
     cas/sha256/<first 2 hex>/<64 hex>    blobs: output files, stdout, stderr, directory trees, key preimages; read-only
     ac/sha256/<first 2 hex>/<64 hex>     records: ActionResult (DEC-0054), named by the task key
     last/<64 hex>                        the key of the last record of a task in a worktree (for --summarize)
     stats/<run id>.json                  the counters of one run (hits, misses, bytes restored), for `cache stats`
     tmp/                                 writes in progress
     .locks/store.lock                    shared by every run that reads or writes, exclusive for gc
     releases/                            unchanged (`docs/store.md`)
   ```
   `CODEBASE_HOME` is the home every other part uses (`docs/store.md`); the same home on a machine means the same store.
2. **Writes.** A blob is written under `tmp/`, synced and renamed to its name; when the name exists the new one is dropped (same digest, same content). The record is written last, once every blob it names is in place; a crash leaves only temporary names and orphan blobs, never a record that names a missing blob. The preimage of the key (the encoding of DEC-0060) is a blob, named in the record, so that `--summarize` and `explain` can compare two keys component by component.
3. **Reads.** A hit reads the record, checks that every blob it names exists, and verifies the digest of every blob it restores or replays while it copies it. A mismatch or a missing blob removes the record (and the bad blob), says so in one warning line with its code, and turns the hit into a miss: the task runs. While the cache is opt-in (DEC-0064) verification is always on; sampling is a later choice, on measurements.
4. **Restore copies**, never hard links: a task that writes into its restored output would change the store. No reflink in schema 1 (`std` has none, and no dependency is added for it).
5. **Last use.** The modification time of a record is set when it is written and on every hit (`File::set_modified`). No access time is read (file systems mount with `relatime` or `noatime`).
6. **Eviction.** A size limit, 10 GiB unless `$CODEBASE_HOME/config.toml` sets `[cache] max_size` (a size as `docs/resources.md` writes memory). `codebase cache gc [--max <size>]` takes the store lock exclusively (waiting up to 10 minutes, as installs wait), removes records from the least recently used until the blobs the kept records reach fit under the limit, then removes every blob no kept record reaches, the `last/` entries whose record is gone, the `stats/` files older than 90 days and the temporary names older than one hour. At the end of a run with the cache on, when the store is over its limit, gc runs if it gets the lock without waiting, and is skipped otherwise. Runs hold the lock shared from their first read to their last write, so gc never removes a blob a running restore needs.
7. **No database.** Durations for scheduling come from `ExecutedActionMetadata` of the last record of a task. Counters are one small JSON file per run. `cache stats` reads them.
8. **One user.** The store has the permissions of the home; several users sharing one store is not supported (DEC-0023's revisit: multi-user build hosts).

## Consequences

- Nothing in the store is the repository's: no file under `.codebase/` is written by the cache, so nothing new must be ignored by git.
- Two worktrees with the same `CODEBASE_HOME` share hits; two homes share nothing.
- A record and its blobs are the format of INI-0006's remote: pushing one is a transport, not a translation (DEC-0054).

## Revisit

Restoring large outputs takes longer than running the task (reflink or hard links with a read-only check, measured); the scan of records for gc takes more than a second; multi-user hosts.
