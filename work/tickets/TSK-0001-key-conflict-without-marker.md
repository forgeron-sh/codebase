+++
id = "TSK-0001"
title = "A key conflict leaves no marker, so --continue accepts it"
status = "triage"
priority = ""
source = "NB-0001 (archive/notebook/NB-0001-key-conflict-without-marker.md)"
closed_by = ""
+++

From the review of MIS-0015, `crates/codebase/src/pending.rs` `unresolved()`. A `keys` conflict (the `patch` mode) leaves no marker or sidecar, so `update --continue` accepts the file as the update wrote it while `--status` still lists it. DEC-0044 wants Codebase to decide the update is finished. A check would record the written hash of the key conflict and require a change or an explicit acknowledgement.
