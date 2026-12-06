+++
id = "TSK-0006"
title = "Error codes CBK-0400 to CBK-0418 and 0425 to 0426 are in codebase-template, 0419 to 0424 in codebase-update"
status = "triage"
priority = ""
source = "NB-0006 (archive/notebook/NB-0006-error-codes-live-in-two-places.md)"
closed_by = ""
+++

From the reviews of MIS-0013 and MIS-0015: two missions took the same numbers because the registry is split between `crates/codebase-template/src/error.rs` and `crates/codebase-update/src/state.rs`. Move the update codes into the template registry, or add a test that fails on a duplicate code.
