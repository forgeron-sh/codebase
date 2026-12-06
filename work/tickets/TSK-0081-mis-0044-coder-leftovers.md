+++
id = "TSK-0081"
title = "MIS-0044 coder leftovers: the layer change outside touches, copies that do not follow, the badge on a placeholder"
status = "triage"
priority = ""
source = "NB-0081 (archive/notebook/NB-0081-mis-0044-coder-leftovers.md)"
closed_by = ""
+++

Found by the coder of MIS-0044 (`work/runs/MIS-0044/report.md`).

- Any change to `layers/base` or `layers/rust` changes the tree hash that the repository's own `codebase.lock` pins (`path:layers/base`), so `codebase::dogfood` and `codebase::lock_keeps_tools` fail until `codebase lock` is run at the root. The root `codebase.lock` is in no mission's `touches`; a layer mission should list it, as it lists `examples/`.
- `tests/fixtures/update/shop-v2/files/layers/base/layer.toml` is a full copy of the base layer with the v2 edits (MIS-0017 said so): a new question in the real layer breaks `update_shop` with "`github_org` is undefined" until the copy is regenerated. Its `ci_timeout` question is now `ask = false`, because base already asks six questions, the limit of `codebase new`.
- `crates/codebase/tests/layers_new.rs` (determinism) swaps the repository name `two` for `one`; a file derived from the name in another form (the initials of the logo) needs its own swap. The test now swaps `>T</text>` for `>O</text>` in `docs/assets/logo.svg`, after asserting that `>T</text>` is there.
- Base now asks six questions (`project_name`, `description`, `licence`, `github_org`, `security_contact`, `ci_provider`): any new asked question in any layer of a shape will hit CBK-0410. `owner` became `ask = false` with the default `@<github_org>/maintainers`.
- Until `github_org` is answered, the CI badge of the README points to `github.com/your-org/<name>`, a broken image. The licence and Rust badges are static `img.shields.io` images: they read nothing of the repository, but each view of the README sends their text to that service.
- The `rust_toolchain` answer of the `rust` layer is a copy of the channel of `rust-toolchain.toml`, held equal by `xtask/tests/socle.rs`. It is recorded in `.codebase/answers.toml`; since README is seeded, a later toolchain bump does not change the badge of an existing repository.
