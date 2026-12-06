+++
id = "TSK-0119"
title = "MIS-0065 leftovers: the task summary of a deep block, the width table, the rows source, the frame rebuild"
status = "triage"
priority = ""
source = "NB-0119 (archive/notebook/NB-0119-mis-0065-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the coder of MIS-0065 (`work/runs/MIS-0065/report.md`).

- N1. The summary line of a task blocked through a skipped step says `needs step lint, which was skipped` and does not name the failed step behind it (`crates/codebase-run/src/text.rs`, outside the `touches` of MIS-0065): only the steps (final block, Markdown, check runs) name it. The scheduler's `Skip::BlockedByStep` holds the direct step only; the root would be found the way `codebase_report::steps::Resolver` finds it.
- N2. The width table of `crates/codebase-report/src/width.rs` is hand-written (East Asian Width of Unicode 15.1, conservative): a character of ambiguous width counts 1, an emoji ZWJ sequence counts each emoji 2, a flag counts 2 each. It is wrong only in the length of a line, never past a wrap for the characters it lists; an unlisted wide character could still wrap one frame.
- N3. The rows come from `LINES` or a fixed 24: Codebase asks the terminal nothing, and a terminal resized during a run is not seen (`COLUMNS` has the same limit). Most shells do not export `LINES`, so 24 is the usual value.
- N4. The live block is still rebuilt in full for each frame (a clone of every instance), now at most once every 25 ms for a plan of more than 100 instances. A frame that cloned only what changed (an `Arc` per instance) would remove the last linear step per frame.
- N5. A small plan (100 instances or fewer) still gets a frame for every change, as before; the 4000-chain test measures the tracker, not the live writer.
- N6. The tests commit of K2, K3 and K4 is one commit, not one per milestone, because `run_checks.rs` holds the tests of all three and the report test file shares its helpers; the code is one commit per milestone (K1 `8061ece`, K2 `87e85ea`, K3 `801561d`); K4 has no code.
- N7. The 4 axes x 64 values timing was taken at the plan (1.0 ms in release, `codebase-plan`), not on the `codebase` binary in release.
