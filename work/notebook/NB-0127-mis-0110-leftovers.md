+++
id = "NB-0127"
title = "MIS-0110 leftovers: a base release touches tests/expect/update, layer texts refuse name@version, the update is silent on a hand patch that became the render"
status = "open"
+++

# NB-0127 MIS-0110 leftovers

From the review (`work/runs/MIS-0110/review.md`) and the coder's report (`work/runs/MIS-0110/report.md`).

- **N1 (contract).** A release of `base` moves the shop-v2 fixture, which changes `tests/expect/update/shop-clean.txt` and `shop-conflict.txt`. The contract of MIS-0110 listed `tests/golden/update/` but not `tests/expect/update/`; the reviewer did not block on it. The lint of `work/prompts/contract.md` should name `tests/expect/update/` with the shop-v2 fixture for any layer release.
- **N2 (trap).** `layers_rules::the_layers_hold_no_real_address_and_do_not_mention_jig_or_bench` reads any whitespace-separated `<word>@<x.y.z>` in a layer text (a changelog included) as an address that must end in `.invalid`. `base@1.6.0` in the 1.6.0 changelog made the gate red (fix round 1). Write a layer and its version as `base 1.6.0` in layer texts; `docs/` is not scanned.
- **N3.** The J3 tests of `base_layer_update.rs` derive the 1.5.0 template by cutting the step block out of the tree's template between two text markers (`TOOLCHAIN_STEP_FIRST_LINE`, `AFTER_STEP`). A later change of that block must keep the markers, or the tests derive a wrong 1.5.0.
- **N4.** `codebase update` prints no line for a managed file whose local change is identical to the new render (MIS-0110 case (b): `check.yml` patched by hand with the same step). A line such as `merged ... (your change is now upstream)` needs `crates/codebase/src/update.rs`.
- **N5.** The template of the shop-v2 fixture (`tests/fixtures/update/shop-v2/files/layers/base/files/.github/workflows/check.yml.j2`) is a copy of the tree's; a change of its `rust` block must be copied there too, or the simulated next version stops being a superset.
- **N6.** The step `rustup toolchain install` is proven by render only: no job of `ci.yml` runs a generated `check.yml` on a fresh runner. The post-merge proof is the first CI run of a new Rust repository after the next release of Codebase.
