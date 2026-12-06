+++
id = "TSK-0042"
title = "The resource broker: holder file races, leftovers and permissions"
status = "triage"
priority = ""
source = "NB-0042 (archive/notebook/NB-0042-the-resource-broker-holder-file-races-le.md)"
closed_by = ""
+++

From the reviews of MIS-0027. The check-then-open race on the holder and slot files is reproducible as a read only (12 of 200 000 `holder()` calls returned a decoy through a symlink swapped in at that instant; a FIFO swapped in then would block the reader): comparing `dev` and `ino` from the earlier `symlink_metadata` with `file.metadata()` after the open (`MetadataExt` on Unix) closes it, for `open_slot` too. A temporary `<class>.<n>.holder.<pid>.<counter>.tmp` is left when a process is killed exactly at the rename (5 of 5 with `strace -e inject=rename:signal=SIGKILL`, 0 of 200 random kills) and nothing sweeps it: sweep `<class>.<n>.holder.*.tmp` while holding that slot lock. Under umask 000 Codebase creates `locks/` 0777 and files 0666: use `DirBuilderExt::mode(0o700)` and `OpenOptionsExt::mode(0o600)`. `write_holder` removes a file it did not create when `create_new` hits an existing temporary name. A FIFO at `$CODEBASE_HOME/config.toml` blocks a class run before anything starts (the owner own file). `com0` and `lpt0` are accepted as class names though listed as reserved. Slot files are created 0644 so a second user of one home gets CBK-0538; removing `locks/slots` or a slot file while held lets a new run take the slot at once (documented). Only Cc characters and the BOM are escaped (bidi overrides pass through but cannot create a line). Not verified on Windows: reserved names as slot file names, rename over an open file, junctions.

Update 2026-11-29: MIS-0028 fixed what concerned `[files.*]` (NB-0034) and, for NB-0042, the check-then-open race (dev and ino), the sweep of leftover temporaries, the modes 0700 and 0600, the removal of a file the broker did not create and `com0`/`lpt0`. What is left is in NB-0044 and the other items of this note.
