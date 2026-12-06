+++
id = "TSK-0047"
title = "MIS-0030 leftovers: npm's cache under --strict on Windows, two names kept without evidence"
status = "triage"
priority = ""
source = "NB-0047 (archive/notebook/NB-0047-mis-0030-strict-windows-leftovers.md)"
closed_by = ""
+++

From the review and fix round of MIS-0030.

- Under `codebase exec --strict` and `codebase run` on Windows, `LOCALAPPDATA` is not kept, so npm keeps its cache in `%USERPROFILE%\npm-cache` instead of `%LOCALAPPDATA%\npm-cache`: a user who runs npm both inside and outside Codebase gets two caches. Keeping `LOCALAPPDATA` would need evidence (W2 of MIS-0030) or an owner decision.
- `WINDIR` and `PATHEXT` are in the shared Windows list only so that the delegate rules keep what they passed before MIS-0030 (owner decision, 2026-11-30); no check shows Node, npm or a delegate tool needs them (diagnostic job 142008774371). If the list is ever narrowed, the reviewer's analysis (CreateProcessW finds the system directories itself; `cmd` defines `PATHEXT` and `ComSpec` for its scripts) is in `work/runs/MIS-0030/review.md`.
