+++
id = "TSK-0004"
title = "A move or rename_project drops the executable bit"
status = "triage"
priority = ""
source = "NB-0004 (archive/notebook/NB-0004-move-drops-the-executable-bit.md)"
closed_by = ""
+++

From the review of MIS-0013, `crates/codebase/src/update.rs` `apply` and `write_file`. Git then shows a delete plus an untracked file. `docs/migrations.md` does not say it; nor that symbolic links and empty directories inside a moved directory are not moved.
