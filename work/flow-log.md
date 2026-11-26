# Flow log

One row per mission run with `work/FLOW.md`. Minutes are from the coder's launch to the merge. "Blocking" counts the blocking findings the reviews found.

MIS-0000 to MIS-0012 ran before the flow (one agent, no independent review) and have no row.

| Mission | Lane | Sessions | Minutes | Blocking found | Rounds | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| MIS-0013 | full | 2 | about 31 (coder) + 8 (reviewer), session time | 0 (one owner decision on J2) | 1 | migrations; first mission of the flow. The coder set `review` where the Stop-when clause said `blocked`. Merged after MIS-0014 and MIS-0015, which forced a hand merge of `update.rs` and a renumbering of two error codes |
| MIS-0014 | light | 2 | about 18 (coder) + 11 (reviewer), session time | 0 | 1 | `check-update`; the commit-locked layer refusal is an owner decision. The coder could not write `report.md` (Write refused to subagents), the orchestrator wrote it |
| MIS-0015 | light | 2 | about 18 (coder) + 9 (reviewer), session time | 0 | 1 | pending update; 4 points for the owner, none blocking. Same report problem as MIS-0014 |
| MIS-0016 | light | 2 | about 15 (coder) + 4 (reviewer), session time | 0 | 1 | agent handoff; the largest run of the flow so far (8 commits, 603 tests); one owner point, the same as MIS-0015 (the policy path in `state.json`). The J1 goldens other than `one-file` were generated from the implementation, which the reviewer judged acceptable |
| MIS-0017 | light | 2 + 1 resumed | about 20 (coder, two runs) + 5 (reviewer), session time | 0 | 1 | shop from v1.0.0 to v2.0.0, tests and fixtures only. The first coder run stopped on a full disk (the `target-*` caches of the earlier missions, 50 GB, deleted by the orchestrator); the resumed coder set `blocked` on J3 (`--abort` leaves an edit outside the update), read by the owner as accepted. The reviewer mutated the engine and the fixtures, and every mutation made a test fail |
| MIS-0018 | light | 2 | about 15 (coder) + 4 (reviewer), session time | 0 | 1 | tool manifest, first mission of INI-0003; new crate `codebase-tools`, 14 codes. The coder could not write `report.md`, the orchestrator did. Tests first; expected diagnostics text was generated from the code, the (code, key, line) table was the oracle written first |
| MIS-0019 | light | 3 | about 25 (coder, two runs) + 8 (reviewer), session time | 0 | 1 | tool lock; the first coder run stopped on Stop-when because the orchestrator's contract left `crates/codebase-contract/` out of `touches` (a contract defect, fixed on `main`, coder resumed). Two of the three `update_tools` tests were run on the old code and fail there |
