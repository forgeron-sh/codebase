+++
id = "TSK-0062"
title = "MIS-0042 review leftovers: unlisted special files, a weak check, workflow cost"
status = "triage"
priority = ""
source = "NB-0062 (archive/notebook/NB-0062-mis-0042-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0042 (`work/runs/MIS-0042/review.md`).

- An untracked FIFO, socket or device created by a task is never reported, because git does not list it. `docs/observe.md` does not say so.
- J2(c)'s `stats.entries < 20` check (`observe_links.rs:71`, `:128`) cannot catch observe following a link, since git never lists beneath a symlink; only J1's `looked_at` count guards it.
- `observe.yml` compiles cargo-nextest and cargo-deny from source on every run while `ci.yml:200-211` caches them; with cancel-in-progress, three of four PR runs were cancelled before they finished.
- A cancelled job uploads `summary.txt` alone: `if-no-files-found: error` does not fire, so an artefact without `report.json` can exist.
- `type changed` (12 characters) breaks the 10-column alignment of the text report.
- Two J4 commits (30fdb23, d776e03) lack the `MIS-0042 J4,` prefix.
- A release build warns of an unused variable `rest` at `crates/codebase/src/tool_common.rs:418` (also NB-0060).
