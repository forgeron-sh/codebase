+++
id = "TSK-0027"
title = "codebase-store: residual limits of the stale rule and of fsync"
status = "triage"
priority = ""
source = "NB-0027 (archive/notebook/NB-0027-codebase-store-residual-limits-of-the-st.md)"
closed_by = ""
+++

From the review of MIS-0021. A temporary download that receives no byte for longer than `stale_after` (default 1 hour) can be removed by `clean_temporary`; `Limits` has no total timeout. Extracted files and directories are not fsynced (only the kept archive and the marker are), so after a power loss a tree with its marker could hold truncated files; `design/05` section 7 says fsync. Decide a policy and test it.
