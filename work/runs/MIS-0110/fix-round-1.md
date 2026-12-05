# MIS-0110 fix round 1

Failure: `layers_rules::the_layers_hold_no_real_address_and_do_not_mention_jig_or_bench` failed on 5af4dd2.

Cause (verified): `layers/base/CHANGELOG.md` line 7 held the token `base@1.6.0` (in the closing marker `>>>>>>> upstream base@1.6.0`); the test splits on whitespace and reads `<word>@<x.y.z>` as an address that does not end in `.invalid`.

Fix: the changelog now says the closing marker is `>>>>>>> upstream` followed by the layer and its version. The test is unchanged. No assertion of `base_layer_update.rs` reads that wording (the entry checks are `rustup toolchain install`, `race`, `rustup >= 1.28.0`, `patched by hand`); its own `base@1.6.0` strings are the real marker, not the changelog. `docs/update.md` is not read by that test and keeps the exact marker.

Check: `cargo test -p codebase --test layers_rules --test base_layer_update`, then fmt and clippy.

The changelog is part of the layer tree: `codebase.lock` and the two `examples/*/codebase.lock` were regenerated (`codebase lock`, `cargo xtask shop`); `cargo xtask shop --check` exits 0.
