+++
id = "TSK-0013"
title = "The shop update test has no seeded file that upstream changes and the user edited"
status = "triage"
priority = ""
source = "NB-0013 (archive/notebook/NB-0013-shop-test-has-no-edited-seeded-file.md)"
closed_by = ""
+++

From the review of MIS-0017, `crates/codebase/tests/update_shop.rs` lines 63 to 87. v2.0.0 changes one seeded file, `tsconfig.base.json`, and it is in the exception set of J1: a bug that overwrote it would give the same bytes as the fresh render, and was caught only by accident of the migration line in the listing. Add a case with a local edit in a seeded file that v2 changes, so the end-to-end test proves that a seeded file is never overwritten.
