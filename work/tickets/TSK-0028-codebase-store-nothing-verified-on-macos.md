+++
id = "TSK-0028"
title = "codebase-store: nothing verified on macOS and Windows"
status = "triage"
priority = ""
source = "NB-0028 (archive/notebook/NB-0028-codebase-store-nothing-verified-on-macos.md)"
closed_by = ""
+++

From the review of MIS-0021. Only read, never run: `try_lock_shared` against an exclusive lock and release of a killed process on Windows, rename onto an open file (`.downloads/<sha>` shared by two tools with the same sha), removal of a read-only tree and of a `.part` file still open, paths near 260 characters, fsync on macOS. CI runs the tests on the three systems; a failure there is the first evidence.

Update 2026-11-28: CI ran the store on macOS and Windows and found two real defects, both fixed in MIS-0021 (macOS refuses to rename a read-only directory, Windows `FlushFileBuffers` needs a write handle) and one test defect. Still never exercised: the kill of a lock holder on Windows and macOS with the lock released by the system, rename onto an open `.downloads/<sha>` on Windows, paths near 260 characters.
