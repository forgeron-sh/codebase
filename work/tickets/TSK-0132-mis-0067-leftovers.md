+++
id = "TSK-0132"
title = "MIS-0067 leftovers"
status = "triage"
priority = ""
source = "NB-0116 (archive/notebook/NB-0116-mis-0067-leftovers.md)"
closed_by = ""
+++

What the coder of MIS-0067 (`work/runs/MIS-0067/report.md`) leaves, and what the mission fixes.

Fixed by MIS-0067:

- NB-0106 V5 (the cost of hashing is above the budget): fixed. A warm no-op run keeps the digests of the files across runs (the stat cache) and the listing across hits; keys are 10 % of a warm run on this repository and 3.6 % on a generated one of 2,000 tasks (`docs/cache.md`, "The cost of hashing").
- NB-0107 N6 (hashing is 90 % to 94 % of a warm run): fixed by the same change.

Leftovers:

- N1: a run that has many misses still lists the files again after each one (`git ls-files`, about 43 ms on 10,000 files): the cold run of the generated repository is 112 s, most of it that and the 2,000 processes. A listing updated by the paths a task wrote (the reverse of C2's rule, for a miss) needs the outputs and the undeclared writes known; `--observe` knows them, a run does not.
- N2: the racy rule (2 s) is covered by unit tests (`crates/codebase-cache/tests/stat.rs`, `cache/tree.rs`), not by the differential test of `crates/codebase/tests/stat_cache.rs`: a rewrite changes the change time, which a test cannot set, so only a rewrite in the same tick as the hashing is a false hit without the rule, and no test can make one on purpose without a clock hook in the run. With the rule taken out the unit tests fail and the differential test stays green.
- N3: `codebase explain hash` and `cache verify` (`task_keys`) do not use the stat cache, so they still read every file they select; `explain.rs` is outside the touches of MIS-0067. Giving them `DiskTree::open_with` and the file of the worktree makes them as fast as a warm run.
- N4: the stat cache is not synced to disk and a failure to write it is silent. It is only a help, a torn or missing file is ignored, so this is safe; a warning would be noise for a read-only home.
- N5: the other cost of a warm key is `Setup::select`, which matches the inputs of a task against every listed file, and `lists` (the digest of the files a project owns), made again for each key. Both are small now (keys are 48 ms of 470 ms on this repository); a project index of the listing would remove the first.
- N6: the tests of `cache/tree.rs` for the stat cache and the listing rule were written with the code, not before it: they need the API they test (`open_with`, the clock of the tests). The integration tests (`stat.rs`, `stat_cache.rs`) were committed first and failed. S2 and S3 are one code commit: the kept listing and the stat cache change the same functions of `run/cache.rs`.
- N7: Windows keeps no digest (no change time in `std`): every file is read, as before MIS-0067.
- N8: `CODEBASE_TEST_STAT` (`off`, `fresh`, `verify`) is read by debug builds only, as `CODEBASE_TEST_CACHE_FAIL` is; the differential test uses it to run the old behaviour beside the new one.
