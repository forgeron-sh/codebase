+++
id = "TSK-0039"
title = "codebase run: scheduler cost and retries"
status = "triage"
priority = ""
source = "NB-0039 (archive/notebook/NB-0039-codebase-run-scheduler-cost-and-retries.md)"
closed_by = ""
+++

From the reviews of MIS-0026. `start_ready` scans every task for every start: 5 000 tasks 38 ms, 20 000 tasks 2.1 s, 50 000 tasks 15.0 s in a release build with the fake executor. Immediate retries of a task that exits 127 write about 138 KB/s of stderr (about 500 MB per hour) by contract semantics; a later failing step of a `&&` chain is retried at once, not with backoff. An exited task whose reader thread does not run for 2 s on a very loaded machine is abandoned and the rest of its output dropped silently. One map entry per abandoned process stays (late EOF).
