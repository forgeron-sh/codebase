+++
id = "TSK-0096"
title = "MIS-0049 review leftovers"
status = "triage"
priority = ""
source = "NB-0096 (archive/notebook/NB-0096-mis-0049-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the MIS-0049 review.

1. `crates/codebase/tests/rust_layer_tasks.rs` (test `run_check_works_with_a_plain_toolchain_as_homebrew_installs_it`, "fails only fmt" half): it asserts the absence of `failed crates/utils#...`. Without `--continue`, `codebase run` starts no task after the first failure, so a skipped utils task passes vacuously and `crates/core#clippy` and `#test` are not checked. Stronger: run with `--continue` and assert `ok` for every task but `crates/core#fmt`. The MIS-0047 test around line 796 has the same pattern.
2. `layers/rust/files/codebase.toml.j2`: `PATH="$dir:$PATH"` splits a `$CARGO_HOME` or `$HOME` that contains `:`. Pathological; the old deny line had the same shape.
3. With rustup, the directory put first is `~/.cargo/bin`, so every `cargo install`ed binary there is visible to the task. Worth a sentence in the layer docs if the strict PATH is advertised as hermetic.
