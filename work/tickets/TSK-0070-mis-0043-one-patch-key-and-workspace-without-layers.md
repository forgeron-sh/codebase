+++
id = "TSK-0070"
title = "MIS-0043: a layer patches one key of a file, and `codebase workspace` ignores the layers"
status = "triage"
priority = ""
source = "NB-0070 (archive/notebook/NB-0070-mis-0043-one-patch-key-and-workspace-without-layers.md)"
closed_by = ""
+++

Found while running MIS-0043 (`work/runs/MIS-0043/report.md`).

- A file declaration of `layer.toml` takes one `patch` with one key path (`crates/codebase-template/src/layer.rs`). A language layer that must add several top-level sections to `codebase.toml` (`kinds`, `ecosystems`, `tasks`, `workflows`) cannot. The lock (`patches = [...]`) and `merge_keys` already handle a list of keys.
- `codebase workspace` builds the model from `codebase.toml` alone, while `codebase plan`, `run` and `check` merge the contract fragments of the layers of `extends` first. With the `[ecosystems.cargo]` of `layers/rust/rules/cargo-lints-inherited/rule.toml`, a fresh Rust repository has its crates as projects in `codebase plan` but `codebase workspace` lists only `.`.
- The contract fragments of `layers/rust` also reach Codebase's own repository: a layer that ships a `[workflows.check]` there would collide with its `[tasks.check]` (CBK-0539).
