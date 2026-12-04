# NB-0107: MIS-0056 review leftovers

status = "open"

Non-blocking findings of the MIS-0056 review, round 1 (`work/runs/MIS-0056/review.md`, sha `b478ee3`).

- N1: `cache verify` copies a link with an absolute target inside the repository as is (`crates/codebase/src/cache/verify.rs:404-406`), so a re-run writes through it into the user's working tree; `docs/cache.md` says the working tree is only read. Fix: point an absolute target inside the root at the same path in the copy, or say the limit in the document. Test: a committed link `packages/a/side -> <repo>/shared` and a task appending to `side/side.txt`; the tree digest must not change.
- N2: the J1 golden has no toolchain-identity and no matrix-value line; only `why.rs` covers them from hand-made components. A matrix value is reachable end to end with a workflow step and two values.
- N3: the automatic collection runs only when the run stored something (`crates/codebase/src/run/cache.rs:441`); a store over a lowered `max_size` with only hits is not collected. Say it in `docs/cache.md`.
- N4: `crates/codebase/src/explain.rs` (`task_keys`) was changed outside the mission's `touches`.
- N5: `cache_stats::a_bad_format_is_a_usage_error` and `cache_gc::a_hit_updates_the_use_time_of_its_record` pass on the code before the mission.
- N6: hashing is 90 % to 94 % of a warm run (NB-0106): the stat cache decision is the owner's, before MIS-0057 reads timings.
