+++
id = "TSK-0015"
title = "The first line of an update prints rust 1.0.0 → 1.0.0"
status = "triage"
priority = ""
source = "NB-0015 (archive/notebook/NB-0015-first-update-line-lists-unchanged-layers.md)"
closed_by = ""
+++

From the review of MIS-0017. The summary line lists a layer that did not change, while the guide says `rust 1.0.0 (unchanged)` and `check-update` lists only `base` and `ts`. Make the three say the same; `docs/update.md` and `tests/expect/update/shop-*.txt` pin the current wording and must change with it. Also assert the content of the `.gitignore` regions (`.idea/`, `coverage/`) in J1, which is only compared with a fresh generation.
