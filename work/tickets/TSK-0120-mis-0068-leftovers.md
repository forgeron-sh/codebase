+++
id = "TSK-0120"
title = "MIS-0068 leftovers: the listing after a miss, the Action's hash from a subdirectory, the remote job's pin"
status = "triage"
priority = ""
source = "NB-0120 (archive/notebook/NB-0120-mis-0068-leftovers.md)"
closed_by = ""
+++

- N1. NB-0116 (MIS-0067) N1 is not done: after a miss that ran, the listing is made again (43 ms on 10,000 files, most of a 2,000-task cold run). A decision is needed on how to know what a task wrote without `--observe`.
- N2. NB-0103 N6 to N9, NB-0118 N4 to N8 and NB-0116 (MIS-0062) N1 to N3 and N5 are still open.
- N3. The job `action-remote` pins the commit of `v0.2.0` and says `version: v0.2.0`: a new release means bumping both in `ci.yml` and the test that holds them (`the_remote_action_job_uses_the_released_action_by_its_tag_commit`).
- N4. The `run` input guard of the Action has no automated test of its own: it is a step of the composite and the job `action` runs it with `check` only.
- N5. NB-0117 N-review-3 (the contract template's `touches` should list `work/flow-log.md` and `work/initiatives/`) is only a note: the template line is `touches = []`.
- N6 (review). `run: |` in a workflow gives `check\n`, which the Action's one-line rule reports as "two lines"; the docs use the inline form. Trim one trailing newline.
- N7 (review). `captured` (`workspace.rs`) is not panic safe and does not nest: fine for its one caller, worth a doc line before a second one.
- N8 (review). The goldens cover the error reason for one diagnostic; several diagnostics were checked by hand.
- N9 (review). The tests of L1 and L2 were committed with the code, not before it.
