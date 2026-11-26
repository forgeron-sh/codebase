# Flow log

One row per mission run with `work/FLOW.md`. Minutes are from the coder's launch to the merge. "Blocking" counts the blocking findings the reviews found.

MIS-0000 to MIS-0012 ran before the flow (one agent, no independent review) and have no row.

| Mission | Lane | Sessions | Minutes | Blocking found | Rounds | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| MIS-0013 | full | 2 | about 31 (coder) + 8 (reviewer), session time | 0 (one owner decision on J2) | 1 | migrations; first mission of the flow. The coder set `review` where the Stop-when clause said `blocked`. Merged after MIS-0014 and MIS-0015, which forced a hand merge of `update.rs` and a renumbering of two error codes |
| MIS-0014 | light | 2 | about 18 (coder) + 11 (reviewer), session time | 0 | 1 | `check-update`; the commit-locked layer refusal is an owner decision. The coder could not write `report.md` (Write refused to subagents), the orchestrator wrote it |
| MIS-0015 | light | 2 | about 18 (coder) + 9 (reviewer), session time | 0 | 1 | pending update; 4 points for the owner, none blocking. Same report problem as MIS-0014 |
| MIS-0016 | light | 2 | about 15 (coder) + 4 (reviewer), session time | 0 | 1 | agent handoff; the largest run of the flow so far (8 commits, 603 tests); one owner point, the same as MIS-0015 (the policy path in `state.json`). The J1 goldens other than `one-file` were generated from the implementation, which the reviewer judged acceptable |
