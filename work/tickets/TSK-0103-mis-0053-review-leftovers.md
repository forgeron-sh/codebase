+++
id = "TSK-0103"
title = "MIS-0053 review leftovers: the overlap test, `codebase update` on arrays, the CI files"
status = "triage"
priority = ""
source = "NB-0103 (archive/notebook/NB-0103-mis-0053-review-leftovers.md)"
closed_by = ""
+++

- N1. The J1 overlap test compares the sum of task durations to the wall clock, not start times, and skips silently without cargo. Compare `started_at` and `ended_at` of `fmt`, `clippy`, `test`. Still open.
- N2. (fixed by the orchestrator) `docs/observe.md` named the old task `check`.
- N3. `codebase update` reports a conflict on a reformatted but identical array (`merge_keys` compares printed form). Compare by value. Still open (out of the scope of MIS-0060).
- N4. The update golden `GUIDE.md` and `expired-waiver.json` changed by more than version text (the real 1.2.0 template is carried); the contract wording could allow it. **obsolete**: a remark on the wording of a closed contract.
- N5. `scope.sh` counts only `check (...)` jobs: a red `checks-report` does not stop a reduced run from citing that commit. **fixed (MIS-0063 J1)**: `scope.sh` now requires every `check (...)` job and the `checks-report` job (when the run has one) to be `success`; test `a_run_with_a_red_checks_report_is_not_a_b` in `xtask/tests/scope.rs`.
- N6. Posted check runs link to their own page, not to the workflow run; the gate detail names only the first failing need. Still open: the posting is in `crates/`, outside MIS-0063.
- N7. The generated `check.yml` checks the contract twice (about 0.2 s). Still open: the generated workflow comes from `layers/`, outside MIS-0063.
- N8. An owner who deleted the `check` workflow gets a CI step that fails on an unknown workflow. Still open: the step comes from `layers/`, outside MIS-0063.
- N9. `checks-report` never fails on a push to `main`: a lost `checks: write` shows only on the next pull request. Still open: needs the posting code in `crates/`, outside MIS-0063.
