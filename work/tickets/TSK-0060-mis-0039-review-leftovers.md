+++
id = "TSK-0060"
title = "MIS-0039 review leftovers: quadratic cost, submodules, a help feature that is off"
status = "triage"
priority = ""
source = "NB-0060 (archive/notebook/NB-0060-mis-0039-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0039 (`work/runs/MIS-0039/review.md`).

- The cost of `plan --affected` is quadratic in tasks times changed paths: with 4,000 tasks and 4,000 changed paths it takes 18.1 s in release against 0.31 s for `plan`. An index of the changed paths by directory would fix it; not needed at the sizes seen so far.
- The binary is built without clap's `help` feature, so no command prints `--help` (exit 2). The strings are in `main.rs`. Turning the feature on touches `Cargo.toml` and every help text; a mission of its own.
- Limits listed in `docs/plan.md`: files inside submodules, `skip-worktree` and `assume-unchanged` files, ignored files a task reads.
- Untested: a workspace directory whose name contains a newline (`git rev-parse --show-prefix` prints it unquoted); read from the code it over-selects through the "everything" fallback.
- A release build warns of an unused variable at `crates/codebase/src/tool_common.rs:418`.
- The J2 usage-error tests could not fail before the code (an unknown option also exits 2); the fix round made them assert clap's message.
