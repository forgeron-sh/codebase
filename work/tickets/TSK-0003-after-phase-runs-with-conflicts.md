+++
id = "TSK-0003"
title = "The after phase of migrations runs even when conflicts remain"
status = "triage"
priority = ""
source = "NB-0003 (archive/notebook/NB-0003-after-phase-runs-with-conflicts.md)"
closed_by = ""
+++

From the review of MIS-0013, `crates/codebase/src/update.rs`. The `after` migrations are written next to conflicted files and the lock stays at the old version. An `after` `toml_set` into a managed TOML file that holds diff3 markers would stop the whole update with `CBK-0426` and leave the conflict unresolvable by hand; not tested. The state file lists the paths migrations wrote under `allowed`; no test covers an update that is both pending and migrated. Decide whether `after` waits for `--continue`.
