+++
id = "NB-0020"
title = "Lax checks of the lock, and a broken lock in a repository without tools"
status = "open"
+++

From the review of MIS-0019. `check_lock` accepts versions `1.0.0-`, `1.0.0+`, `01.0.0`, `1.0` as exact, and the URL `https://x y` (URL hygiene is NB-0016, for MIS-0020). A repository with no tools but a syntactically broken lock gets a `tool-lock` CBK-0441 error although the contract says such a repository is not checked: decide and write it down. The `check-` prefix filter in `crates/codebase-tools/tests/manifest.rs` should name the known files. Byte-for-byte output of the lock on macOS and Windows is only confirmed by CI.
