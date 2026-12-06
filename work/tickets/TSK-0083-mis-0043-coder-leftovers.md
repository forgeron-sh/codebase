+++
id = "TSK-0083"
title = "MIS-0043 coder leftovers: rust layer tasks and patch keys"
status = "triage"
priority = ""
source = "NB-0083 (archive/notebook/NB-0083-mis-0043-coder-leftovers.md)"
closed_by = ""
+++

Found while building MIS-0043 (`work/runs/MIS-0043/report.md`). None blocks the mission.

- `exact_versions = "all"` of the generated `[ecosystems.cargo]` reports at error: a built-in rule (`versions-exact`) takes its severity from `[policy] severity_default` only, so "all, at warning" cannot be said for one ecosystem. The orchestrator asked for warning, pending the owner.
- A rust-workspace repository with no crate yet fails `codebase plan check` and `codebase run check` with CBK-0522: the steps `fmt`, `clippy`, `test` select no task until `codebase add crate` runs. A workflow step that may select nothing would need an engine change.
- A fresh repository has no `Cargo.lock`; the first cargo task writes it at the root, outside `target/`. Until it is committed, it is a changed path, and since `/Cargo.lock` is an input of `clippy` and `test`, `--affected` selects every crate.
- The cargo-finding loop is written four times in `layers/rust/files/codebase.toml.j2` (a TOML task cannot share a script). A change to where cargo is looked for must be made in each.
- The tasks are `sh` scripts: on Windows, `codebase run` gives a `script` to `cmd`, so the generated tasks do not run there (Windows runners are out of the scope of MIS-0043).
- `kept_keys` of an update outcome (an owner's table under a newly patched key, and the older "gone upstream, edited locally" keys) is not printed by `codebase update`; only the library reports it.
- The mission's `touches` names `design/04-templates-and-update.md`, which does not exist; the file edited is `design/04-scaffold-and-update.md`.
