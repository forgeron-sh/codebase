+++
id = "NB-0002"
title = "--abort after a commit made during the update leaves git status non-empty"
status = "open"
+++

From the review of MIS-0015. `--abort` restores the paths of the state from the start commit and exits 0, but HEAD stays on the user's commit, so `git status --porcelain` is not empty. It says so on its last line. It should refuse, or warn before acting, when HEAD is no longer the start commit.
