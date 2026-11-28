+++
id = "NB-0028"
title = "codebase-store: nothing verified on macOS and Windows"
status = "open"
+++

From the review of MIS-0021. Only read, never run: `try_lock_shared` against an exclusive lock and release of a killed process on Windows, rename onto an open file (`.downloads/<sha>` shared by two tools with the same sha), removal of a read-only tree and of a `.part` file still open, paths near 260 characters, fsync on macOS. CI runs the tests on the three systems; a failure there is the first evidence.
