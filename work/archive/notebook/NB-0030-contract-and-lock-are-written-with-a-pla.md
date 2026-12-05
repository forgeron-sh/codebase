+++
id = "NB-0030"
title = "Contract and lock are written with a plain fs::write"
status = "fixed"
+++

From the review of MIS-0022. `tool add` and `setup` write `codebase.lock` then `codebase.toml` with `fs::write`: a crash between the two leaves a lock entry the contract does not list (CBK-0454) or the reverse (CBK-0453), which `codebase check` reports and a second `tool add` repairs; a crash in the middle of one write truncates the file. `codebase lock` (`extends.rs`) does the same. A temp file and a rename, for both files, would close it.

Fixed by MIS-0024 (2026-11-28).
