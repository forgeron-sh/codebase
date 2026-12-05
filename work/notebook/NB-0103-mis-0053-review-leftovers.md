+++
id = "NB-0103"
title = "MIS-0053 review leftovers: the overlap test, `codebase update` on arrays, the CI files"
status = "open"
+++

# NB-0103 MIS-0053 review leftovers

- N1. The J1 overlap test compares the sum of task durations to the wall clock, not start times, and skips silently without cargo. Compare `started_at` and `ended_at` of `fmt`, `clippy`, `test`. Still open.
- N2. (fixed by the orchestrator) `docs/observe.md` named the old task `check`.
- N3. `codebase update` reports a conflict on a reformatted but identical array (`merge_keys` compares printed form). Compare by value. Still open (out of the scope of MIS-0060).
- N4. The update golden `GUIDE.md` and `expired-waiver.json` changed by more than version text (the real 1.2.0 template is carried); the contract wording could allow it. **obsolete**: a remark on the wording of a closed contract.
- N5. `scope.sh` counts only `check (...)` jobs: a red `checks-report` does not stop a reduced run from citing that commit. Decide whether it is a merge condition. Still open (a CI-file point).
- N6. Posted check runs link to their own page, not to the workflow run; the gate detail names only the first failing need. Still open (a CI-file point).
- N7. The generated `check.yml` checks the contract twice (about 0.2 s). Still open (a CI-file point).
- N8. An owner who deleted the `check` workflow gets a CI step that fails on an unknown workflow. Still open (a CI-file point).
- N9. `checks-report` never fails on a push to `main`: a lost `checks: write` shows only on the next pull request. Still open (a CI-file point).
