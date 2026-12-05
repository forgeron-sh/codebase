+++
id = "NB-0004"
title = "A move or rename_project drops the executable bit"
status = "open"
+++

From the review of MIS-0013, `crates/codebase/src/update.rs` `apply` and `write_file`. Git then shows a delete plus an untracked file. `docs/migrations.md` does not say it; nor that symbolic links and empty directories inside a moved directory are not moved.
