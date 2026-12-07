+++
id = "TSK-0135"
title = "Tests write the layers' versions by hand, so every bump of a layer edits several tests and fixtures"
status = "in_progress"
priority = "medium"
source = "MIS-0098 review (B1) and MIS-0100 report"
closed_by = ""
+++

## What

`base_layer_update.rs`, `rust_layer_update.rs`, `update_shop.rs` and `engine_dogfood.rs` (and `tool_cli.rs`) assert literal versions such as `1.5.0` or `1.7.0`, and the `shop-v2` change set of the update fixtures names the next version by hand. A mission that bumps a layer must find and edit them all. MIS-0098 missed one and its review failed (B1). MIS-0100 edited four test files, a fixture and goldens under `tests/golden/update/`.

## Wanted

The tests read the version of the tree from `layers/<name>/layer.toml` and assert relations: the tree's version, the next minor for the change set, its CHANGELOG entry. A bump of a layer then edits no test.

## Triage

Written on 2026-12-07 by `nf-plan`: planned with MIS-0106.
