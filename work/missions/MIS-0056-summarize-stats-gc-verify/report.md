# MIS-0056 report (condensed by the orchestrator from the coder's hand-back)

Built: J1 `run --cache --summarize` and `cache.miss` (run JSON schema regenerated); J2 `cache gc [--max]` (LRU records, then unreachable blobs, under the exclusive store lock; automatic collection at the end of a run only when it stored something, the store is over its limit and the lock is free; CBK-0610 to CBK-0612); J3 `cache stats [--format text|json]` (`codebase-cache-stats/1`, per-run counter files in `cache/stats/`); J4 `cache verify [--sample n] [<target>...] [--fix]` (re-run in a temporary copy against an empty store; copy removed on Ctrl-C, SIGTERM, SIGHUP); J5 measurement and docs.

V5 (release, warm run, every task a hit, `--jobs 8`): this repository 2,443 files, 318 tasks, 5.1 s, 90 % of it on keys; generated 10,002 files, 2,000 tasks, 91 s, 94 % on keys. Cause: the file listing is dropped after every finished task (hits included), so each later key lists and reads the files again. With the listing made once: 0.7 s and 6.6 s. Reverted; a stat cache is proposed in NB-0106, not built.

Deviations: hidden `run --cache-home <dir>` (requires `--cache`); `verify` with no target verifies every task name; `CODEBASE_CACHE_TIMING` and a `Spent` struct; a local size parser in `codebase_cache::size` (`codebase-broker` not in `touches`); J1 toolchain and matrix cases covered only by pure tests in `why.rs`; a task needing a non-reproducible task reports CBK-0612.

Tests changed after their commit: cache_gc assertions, stats golden placeholder, indexing replaced by `get`/`pointer` (see the coder's commits).

Not checked: Windows and macOS (links in the verify copy, stopping the re-run); swap of a directory for a link between a check and a write by another process of the same user; permission tests skip as root.

Gate by the coder: per-package nextest batches green (disk was full); the orchestrator re-ran clippy clean after the merge. A full workspace nextest is for the reviewer.
