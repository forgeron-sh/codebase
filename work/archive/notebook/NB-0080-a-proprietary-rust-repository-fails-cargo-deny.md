+++
id = "NB-0080"
title = "A Rust repository made with `licence = \"Proprietary\"` fails `cargo deny check licenses`"
status = "fixed"
+++

Found by the coder of MIS-0044.

`codebase new demo --shape rust-workspace --answers` with `licence = "Proprietary"`, then `codebase add crate core` and `cargo deny check licenses` in the generated repository: `error[unlicensed]: core = 0.0.0 is unlicensed`. The workspace crates declare `license = "Proprietary"` (the contract's `[licences] default`, which the `licence` rule compares), which is not an SPDX identifier, and the `deny.toml` that the `rust` layer seeds checks the workspace's own crates as well as its dependencies.

Adding `[licenses.private] ignore = true` to `layers/rust/files/deny.toml` makes the check pass (tried by hand on the same repository): cargo-deny then skips the crates that are not published (`publish = false` is set by the layer's workspace `Cargo.toml`) and keeps the allow-list for every dependency, so the no-GPL rule is unchanged. MIS-0044 did not make the change: its launch allowed only the toolchain badge in `layers/rust`, while MIS-0043 works there. It matters as soon as MIS-0043's `deny` task runs on a proprietary repository.

Related: `Proprietary` is not SPDX. npm's convention for a private package is `"license": "UNLICENSED"`, and SPDX's is `LicenseRef-<name>`. The layers write the same string everywhere because the `licence` rule compares the manifest's value with the contract's default byte for byte.

Fixed by MIS-0043: `layers/rust/files/deny.toml` has `[licenses.private] ignore = true`; `crates/codebase/tests/rust_layer_tasks.rs` checks the file, and runs `cargo deny check licenses` on a proprietary repository when cargo-deny is installed (it fails without the section).
