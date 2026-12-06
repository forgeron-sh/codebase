+++
id = "TSK-0034"
title = "Write safety: what MIS-0024 left"
status = "triage"
priority = ""
source = "NB-0034 (archive/notebook/NB-0034-write-safety-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0024. `codebase lock` still writes no `[files.*]` entries, so it drops those of an existing lock (measured on a copy of `examples/shop`: the lock goes from its full size to 482 bytes, 26 entries lost); the same kind of loss as NB-0019, which the contract left as before. A CRLF lock becomes LF after `codebase lock`. The owner and group of a replaced file are not kept, only its mode. A `codebase.lock` or `codebase.toml` that is a symlink is replaced by a regular file by the rename (`fs::write` wrote through the link). A temporary name of 250 bytes fails with ENAMETOOLONG (irrelevant for the two fixed names). Four J1 tests cannot fail against an always-erroring stub; two of the fix-round tests guard an end state only (the file mode window and the read-only contract). Nothing verified on Windows (rename onto an existing or read-only file) or macOS (`F_FULLFSYNC`) before CI.

Update 2026-11-29: MIS-0028 fixed what concerned `[files.*]` (NB-0034) and, for NB-0042, the check-then-open race (dev and ino), the sweep of leftover temporaries, the modes 0700 and 0600, the removal of a file the broker did not create and `com0`/`lpt0`. What is left is in NB-0044 and the other items of this note.
