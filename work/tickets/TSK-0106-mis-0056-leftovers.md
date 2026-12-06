+++
id = "TSK-0106"
title = "MIS-0056 leftovers and the proposal of V5"
status = "triage"
priority = ""
source = "NB-0106 (archive/notebook/NB-0106-mis-0056-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of MIS-0056 (`--summarize`, `cache stats`, `cache gc`, `cache verify`, the cost of hashing).

## Proposal (V5): the cost of hashing is above the budget; a new decision is needed

Measured on a warm run where every task is a hit, release build, `CODEBASE_CACHE_TIMING=1` (numbers and method in `docs/cache.md`, "The cost of hashing"):

- this repository, 2,443 files, 318 tasks: warm run 5.1 s, keys 4.6 s (90 %), store reads 12 ms, restores 4 ms; `codebase plan` 63 ms.
- generated repository, 10,002 files, 2,000 tasks: warm run 91 s, keys 85.5 s (94 %), store reads 114 ms, restores 34 ms; `codebase plan` 110 ms.
- With the files listed once instead of after every task that ended (an experiment, reverted): 0.7 s and 6.6 s; keys 0.3 s (40 %) and 4.0 s (61 %).

Hashing is far above the 10 % budget of DEC-0021 and DEC-0060. Two causes, in order of weight: `On::finished` of `run/cache.rs` drops the listing of the files after every task that ended, a hit included, so each later key runs `git ls-files` again and reads the files again (about 43 ms per task on 10,000 files); and the files are read and hashed on every run. The decision to take, as `design/06` §12 says: a persistent cache of file hashes keyed by path, size, modification time and inode (the stat cache), and a listing that is updated by the paths a task wrote (the paths of its record, for a hit) instead of made again. Not built here (out of scope of MIS-0056). A cheaper first step that needs no decision: do not drop the listing after a hit of a task whose `outputs` are empty (nothing was written); it changes nothing for tasks with outputs, which is most of them.

## Findings

- J1: the end-to-end cases of the toolchain identity and of a matrix value are covered by the pure tests of `tests/why.rs` only; the fixtures to change a toolchain or a matrix value in a run were not built.
- `cache gc` stops keeping records at the first one that does not fit (so a record is never kept over an older one); a store with one huge record and many small ones loses small ones that would have fit. Deliberate: the order is the rule.
- `cache gc --max` reads sizes with `codebase_cache::size`, a second reader of the units of `docs/resources.md` next to the one of `codebase-broker`; `crates/codebase-broker` is not in `touches`. One of them should call the other.
- `cache verify` re-runs with the hidden flag `run --cache-home <dir>` (the home whose `cache/` is the store of the run); an alternative is an environment variable, which tasks and nested runs would inherit.
- `cache verify` copies the whole working tree (node_modules included) per task re-run; a hard-link or reflink copy would be cheaper and is left to the day reflinks are decided.
- `cache verify` on Windows: links are refused in the copy (the copy fails with CBK-0612) and the stop on Ctrl-C does not signal the re-run (no `rustix`): CI runs Linux only.
- A task that needs a task that is not reproducible changes its own key in the copy: `verify` says the task was not re-run (CBK-0612), not that it is not reproducible. Verify the needed task first.
- The counters of a run are written even when the run has no task that uses the cache (a plan of built-in steps only): `runs` counts it.
- `kill -9` of `cache verify` leaves its `codebase-verify-*` directory in the temporary directory: nothing removes it later.
