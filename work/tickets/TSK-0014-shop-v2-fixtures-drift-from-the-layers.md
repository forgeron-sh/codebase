+++
id = "TSK-0014"
title = "The shop-v2 fixtures are full copies of layer files and drift silently"
status = "triage"
priority = ""
source = "NB-0014 (archive/notebook/NB-0014-shop-v2-fixtures-drift-from-the-layers.md)"
closed_by = ""
+++

From the review of MIS-0017, `tests/fixtures/update/shop-v2/files/layers/*/layer.toml`. They differ from `layers/base` and `layers/ts` only by the intended edits today, and nothing diffs them. Guard them with a test that compares them with `layers/` modulo the known edits, or build them by overlay.
