+++
id = "TSK-0061"
title = "MIS-0041 review leftovers: a report swapped for a symlink, observe and reports, limits without tests"
status = "triage"
priority = ""
source = "NB-0061 (archive/notebook/NB-0061-mis-0041-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0041 (`work/runs/MIS-0041/review.md`).

- `crates/codebase/src/run/reports.rs:193` and `:333`: a report swapped for a symlink after the walk is followed (reproduced once in 25 runs, by a process the task leaves running). Reject `is_symlink()` at the second check, or open with `O_NOFOLLOW` and take length and mtime from the open file. Only test names and messages reach the JSON.
- A fresh hard link to a file outside the project is read as a report; it cannot be detected. Say it in the limits of `docs/run.md`.
- `--observe` reports a task's JUnit files as written outside its outputs on every run, because `reports` globs are not declared writes. To decide.
- `--json F --observe-report F` (same path): the observe report silently replaces the run JSON. Refuse as a usage error or document it.
- The 64 MiB per-attempt limit (CBK-0564) has no end-to-end test.
- The file search in `reports.rs` reads and sorts a whole directory listing before the 100-file limit applies.
- `design/11` §2 says `codebase-junit` is used by the binary only, while `deny.toml` also allows `codebase-run`: align the sentence.
- `docs/cli.md` does not list `run --json` or `--annotate` (MIS-0040's file).
- Commit 71402ca (J4 tests) does not compile on its own.
- A full `ci` run on the head is needed before `main`; macOS and Windows are off by the owner's decision (2026-12-03).

From MIS-0042 and the merge, to keep with them:

- `codebase-fetch` `deep_paths_stay_within_the_bound_of_the_path_table` missed its 60 s bound under load (62.7 s, 66 s): instable.
- `codebase-broker` `the_second_process_waits_and_gets_the_slot_when_the_first_exits` failed once under load.
- `xtask` and `observe.yml` install cargo-deny 0.21.0 although the MIS-0042 contract lists only nextest (the check task's tests need it).
