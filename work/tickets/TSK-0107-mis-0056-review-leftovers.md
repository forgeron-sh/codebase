+++
id = "TSK-0107"
title = "MIS-0056 review leftovers"
status = "triage"
priority = ""
source = "NB-0107 (archive/notebook/NB-0107-mis-0056-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the MIS-0056 review, round 1 (`work/runs/MIS-0056/review.md`, sha `b478ee3`).

- N1: (fixed by MIS-0058) `cache verify` copies a link with an absolute target inside the repository as is (`crates/codebase/src/cache/verify.rs:404-406`), so a re-run writes through it into the user's working tree; `docs/cache.md` says the working tree is only read. Fix: point an absolute target inside the root at the same path in the copy, or say the limit in the document. Test: a committed link `packages/a/side -> <repo>/shared` and a task appending to `side/side.txt`; the tree digest must not change.
- N2: the J1 golden has no toolchain-identity and no matrix-value line; only `why.rs` covers them from hand-made components. A matrix value is reachable end to end with a workflow step and two values.
- N3: (fixed by MIS-0058) the automatic collection runs only when the run stored something (`crates/codebase/src/run/cache.rs:441`); a store over a lowered `max_size` with only hits is not collected. Say it in `docs/cache.md`.
- N4: `crates/codebase/src/explain.rs` (`task_keys`) was changed outside the mission's `touches`.
- N5: `cache_stats::a_bad_format_is_a_usage_error` and `cache_gc::a_hit_updates_the_use_time_of_its_record` pass on the code before the mission.
- N6: hashing is 90 % to 94 % of a warm run (NB-0106): the stat cache decision is the owner's, before MIS-0057 reads timings.

Update 2026-12-05, MIS-0058: N1 fixed in `crates/codebase/src/cache/verify.rs`: a link whose target is absolute and inside the working tree points, in the copy, at the same path inside the copy; when any link of the copy resolves outside it (an absolute target outside the root, or a relative one that climbs out), no task is re-run in that copy and the task is `not re-run` with CBK-0612 and the link named. Checked by `cache_verify::an_absolute_link_inside_the_repository_points_into_the_copy_and_the_tree_is_unchanged` and `a_link_that_leaves_the_repository_makes_the_task_not_verifiable_and_it_is_not_re_run` (both fail on the code before). N3: `docs/cache.md` says that the automatic collection runs only after a run that stored something. N2, N4 to N6 stay open.
