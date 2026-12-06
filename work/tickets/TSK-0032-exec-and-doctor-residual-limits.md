+++
id = "TSK-0032"
title = "exec and doctor: residual limits"
status = "triage"
priority = ""
source = "NB-0032 (archive/notebook/NB-0032-exec-and-doctor-residual-limits.md)"
closed_by = ""
+++

From the review of MIS-0023. `doctor` checks the home by mode bits, so it can say ok when the user cannot create it (ownership not considered; a probe in the parent would settle it). Native files (`rust-toolchain.toml`, `go.mod`, `Cargo.lock`) are read without a size bound and through symlinks to outside the repository; only the pin and a hash are printed. `probe()` cleanup removes an existing file of the same name on AlreadyExists (the name holds the PID and nanoseconds). Non-UTF-8 PATH directories are converted lossily by the lookup, so a command in one is not found though the child gets the PATH unchanged. Windows PATH splitting ignores quoted entries. `doctor` prints the full cargo path, which holds the home directory.
