+++
id = "TSK-0115"
title = "MIS-0061 review leftovers"
status = "triage"
priority = ""
source = "NB-0115 (archive/notebook/NB-0115-mis-0061-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of `work/runs/MIS-0061/review.md`.

- N1: commit `5512119` carries the K2 tests and the code together, so "tests first" is not visible in the history (the tests were written before the code and failed on the old code).
- N2: a layer that says `[cache] enabled = true` is reported under CBK-0411 (a layer that does not load) wrapping the CBK-0613 message, not as CBK-0613 itself; exit 2 is right. `docs/cache.md` could say so.
