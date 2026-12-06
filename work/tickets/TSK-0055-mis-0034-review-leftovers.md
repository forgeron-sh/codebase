+++
id = "TSK-0055"
title = "MIS-0034 review leftovers: an escaped-key test without an escape, arbitrary_precision, a stalled handshake"
status = "triage"
priority = ""
source = "NB-0055 (archive/notebook/NB-0055-mis-0034-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0034 (`work/runs/MIS-0034/review.md`).

- In `an_index_entry_keeps_only_the_string_under_its_key` (`crates/codebase-store/src/latest.rs`), the case commented "An escaped key" holds no escape, so it cannot catch a regression on escaped keys. The behaviour is right (the review's differential run covered it); the case should hold `path` or similar.
- The identical results of the H3 reader depend on `serde_json`'s `arbitrary_precision` feature staying off in the workspace: with it on, numbers reach the visitor as a map and the shape errors change. A test or a `cargo deny`/feature check would pin it.
- Whether `http.lowSpeedLimit`/`lowSpeedTime` also end a connection or TLS handshake that stalls before any byte is not checked; git documents them for transfers. A deadline in the helper for every caller (NB-0048) would cover it.
- H5 asked `docs/tools.md` to name CBK-0501; `crates/codebase-tools/tests/schema.rs::every_code_of_the_crate_is_listed_and_listed_once` refuses codes of other crates there, so the constant is named instead (NB-0054). A contract should not ask for a code in a document of another crate.
