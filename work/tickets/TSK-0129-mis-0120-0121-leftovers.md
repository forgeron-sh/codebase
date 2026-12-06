+++
id = "TSK-0129"
title = "MIS-0120 and MIS-0121 leftovers: ready_when merges by key between layers, the stuck-task guard, naming"
status = "triage"
priority = ""
source = "NB-0129 (archive/notebook/NB-0129-mis-0120-0121-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0120/review.md` and `work/runs/MIS-0121/review.md`.

- N1. Two `[tasks.x]` texts merge `ready_when` by key (a `port` from a layer and a `log` from the repository are both kept), as `resources` does; only a `[project."x".tasks.x]` replaces it whole. The contract said "replaced as a whole". The owner should confirm which is wanted; MIS-0122 may meet a table with two probes.
- N2. The `plan_cli` test "every code follows the last" now allows a second range (CBK-0680 to CBK-0684); it no longer catches an accidental gap there.
- N3. DEC-0080 point 6, at most one interactive task per run, is left to MIS-0123.
- N4. The guard that fails a task that cannot get a slot because services hold them (`every slot is held by the services it needs`) is the coder's addition; MIS-0122 should make it a plan error before the run.
- N5. A held service plus an independent exclusive task waits until Ctrl-C by design; say so in `docs/run.md` when MIS-0122 documents services.
- N6. `ReadyAnswer` (scheduler) and `Readiness` (contract and scheduler task) are easy to confuse.
