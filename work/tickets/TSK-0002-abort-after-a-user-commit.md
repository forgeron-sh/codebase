+++
id = "TSK-0002"
title = "--abort after a commit made during the update leaves git status non-empty"
status = "triage"
priority = ""
source = "NB-0002 (archive/notebook/NB-0002-abort-after-a-user-commit.md)"
closed_by = ""
+++

From the review of MIS-0015. `--abort` restores the paths of the state from the start commit and exits 0, but HEAD stays on the user's commit, so `git status --porcelain` is not empty. It says so on its last line. It should refuse, or warn before acting, when HEAD is no longer the start commit.
