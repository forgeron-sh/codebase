+++
id = "TSK-0033"
title = "exec --strict on Windows and the other unverified platforms"
status = "triage"
priority = ""
source = "NB-0033 (archive/notebook/NB-0033-exec-strict-on-windows-and-the-other-unv.md)"
closed_by = ""
+++

From the review of MIS-0023. Never run on Windows or macOS before CI: a `--strict` child without `SystemRoot` and `WINDIR` (the contract allowlist has neither; `delegate.rs` adds them on Windows), PATHEXT case and `.cmd` lookup, environment names compared without case, `std::path::absolute` of mixed separators, fixture tools copied from the test binary (code signature on macOS), a home of mode 0555 as a non-root user, an x86-64 CPU without SSE4.2, the ARM runners (the bun line is dropped there).
