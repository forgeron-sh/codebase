+++
id = "TSK-0097"
title = "MIS-0048 review leftovers"
status = "triage"
priority = ""
source = "NB-0097 (archive/notebook/NB-0097-mis-0048-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the MIS-0048 review.

1. The fixture `tests/fixtures/update/base-1.0.0/` is `layers/base` at `daa7b16^`, not `5faedf4` as the Constraints name (the last 1.0.0 commit; it carries the AGENTS.md GUIDE line the changelog lists).
2. `layers/base/layer.toml:97`: `docs/assets/logo.svg` has no `when`, so `new` and `update` seed it even when `logo` is empty or names another path, while the question help says "empty for none". Owner decision needed (for example `when = "logo == 'docs/assets/logo.svg'"`).
3. When the owner made `docs/assets/logo.svg` before the update, it is listed `kept ... (seeded: yours since creation)` although Codebase never created it. Wording only.
4. `update_from_base_1_0_0_takes_the_new_answers_from_a_file` passes with the tree's base at 1.0.0: it does not assert the version reached. The end-to-end test does.
5. Commit 9f6e302 is titled `docs(work): MIS-0048 review` but only edits the mission status and Log.
