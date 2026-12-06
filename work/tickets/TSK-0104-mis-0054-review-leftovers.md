+++
id = "TSK-0104"
title = "MIS-0054 review leftovers"
status = "triage"
priority = ""
source = "NB-0104 (archive/notebook/NB-0104-mis-0054-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the MIS-0054 reviews (rounds 1 to 4).

- N1. The executable bit on Unix comes from the disk, on Windows from the index: they disagree with `core.fileMode=false`, NTFS or vfat mounts and `git update-index --chmod`. Prefer the index mode for tracked files everywhere.
- N3. The cross-system byte equality of `tests/expect/cache/repo-*.json` is asserted by tests that no job runs while macos-15 and windows-2025 are commented out; the `#[cfg(not(unix))]` code of `tree.rs` is compiled by no job and no fixture has a Windows symlink. Re-enable the matrix (nightly) and run `explain_hash` and `codebase-vcs --test files` first.
- N6. `hashed_values` is a second loop beside the run's `declared_values`; add a test that compares them. `explain hash` prints a key for a contract with `[env] mode = "loose"`, which `codebase run` refuses: MIS-0055 must not key a task the run does not run.
- N7. S7 (`record`) was written with its tests in one commit. J5 runs on an in-memory tree, so the disk reading is not in that property.
- N9. `design/11` says `codebase-cache` uses `sha2` and `prost`; it also uses `serde`, `serde_json`, `schemars`. `Mutation` and `preimage_with` are public `#[doc(hidden)]` hooks in the shipped crate: use `cfg(test)` or a feature.
- N10. Tracked-but-missing files are dropped from the key without a warning: add a CBK-0602 family warning.
- N12. DEC-0060 6 lists four keyless reasons; the dependency-project rule (a submodule or a non-UTF-8 name in a project the task depends on) and the submodule rules are wider. Name them at the next revision of DEC-0060 (owner call).
- N14. `list_files` returns a lossy `path` plus a `non_utf8` flag: prefer raw bytes. Any new reader (MIS-0055's store, `--affected`) must handle the flag.
- N15. The J5 generator has no submodule and its in-memory tree has no `submodules_reached`: the submodule rules (reach, exclusion, dependency project) are checked only by fixed examples. A generated submodule position and a keyless oracle would have found B4 and B5.
- N16. A flagged entry that collapses a valid U+FFFD name and a non-UTF-8 name loses the valid file's mode and name (conservative, documented).
- N17. The wildcard rule is conservative: a single `*` or `?` in the last segment (`src/*.ts`) reaches every gitlink below the directory, and `/**/*.ts` makes every task keyless when the repository holds any gitlink. Counting wildcard segments would remove the first.
- N18. The exclusion test builds strings per glob per gitlink: precompute the excluded gitlinks.
- Submodule keyed by its gitlink commit id: a new component, a new `key_schema`, an owner decision (DEC-0060). Until then a task that selects a submodule is keyless.
