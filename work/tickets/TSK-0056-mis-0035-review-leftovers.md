+++
id = "TSK-0056"
title = "MIS-0035 review leftovers: a step line across layers, commit-msg's exit code undocumented, steps on one line"
status = "triage"
priority = ""
source = "NB-0056 (archive/notebook/NB-0056-mis-0035-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0035 (`work/runs/MIS-0035/review.md`).

- `Sources::steps` (`crates/codebase-plan/src/sources.rs`): when a step is written twice in one layer and also appears in a later layer, its first occurrence is placed in the later text. With layer 1 `ci = ["all", "all"]` and layer 2 `ci = ["x", "all"]`, merged step 1 is reported at layer 2's line instead of layer 1's. The two lines are now distinct (before, both pointed at the same line), but step 1's is not exact. A test with that layout would pin the fix. **fixed (MIS-0036)**: `a_step_repeated_in_a_layer_and_in_a_later_layer_points_at_the_entry_it_comes_from` (`crates/codebase-plan/tests/workflow.rs`) has that layout.
- `codebase commit-msg` shares the loader and now exits 2 on a workflow problem of the merged contract, as it already did for the same problem inside one text; `docs/cli.md` names `check`, `plan` and `run` only. **fixed (MIS-0036)**: `docs/cli.md` names `codebase commit-msg` among the commands that exit 2 (checked by hand).
- Steps written on one line (`steps = ["check", "check"]`) give the same line twice with no column; only "step 1" and "step 2" in the message tell them apart. Still open.
